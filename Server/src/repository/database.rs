//! Local MySQL only. URL parameters and remote transports require a separate TLS policy.
use std::{env, io, time::Duration};

use mysql::{Opts, OptsBuilder, Pool, PoolConstraints, PoolOpts, PooledConn};
use ripple_wire::pb::ErrorCode;
use tokio::sync::Semaphore;

const POOL_SIZE: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(5);
static WORKERS: Semaphore = Semaphore::const_new(POOL_SIZE * 2);

fn options(url: &str) -> io::Result<OptsBuilder> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "RIPPLE_MYSQL_URL requires a user, 127.0.0.1 and a database without URL parameters",
        )
    };
    if url.contains(['?', '#']) {
        return Err(invalid());
    }
    let opts = Opts::from_url(url).map_err(|_| invalid())?;
    if opts.get_ip_or_hostname() != "127.0.0.1"
        || opts.get_user().is_none_or(str::is_empty)
        || opts.get_db_name().is_none_or(str::is_empty)
    {
        return Err(invalid());
    }
    let limits = PoolConstraints::new(1, POOL_SIZE).expect("valid pool bounds");
    Ok(OptsBuilder::from_opts(opts)
        .prefer_socket(false)
        .pool_opts(PoolOpts::default().with_constraints(limits))
        .tcp_connect_timeout(Some(TIMEOUT))
        .read_timeout(Some(TIMEOUT))
        .write_timeout(Some(TIMEOUT)))
}

pub(crate) fn open() -> io::Result<Pool> {
    let url = env::var("RIPPLE_MYSQL_URL")
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Missing RIPPLE_MYSQL_URL"))?;
    Pool::new(options(&url)?).map_err(|_| io::Error::other("Cannot connect to local MySQL"))
}

pub(crate) fn connection(pool: &Pool) -> Result<PooledConn, ErrorCode> {
    pool.try_get_conn(TIMEOUT).map_err(unavailable)
}

// Driver errors can include SQL, bound values or connection details.
pub(crate) fn unavailable(_: mysql::Error) -> ErrorCode {
    ErrorCode::Unavailable
}

// Limit work before spawning so a slow disk or database cannot occupy every blocking thread.
pub(crate) async fn run<T: Send + 'static>(
    job: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let permit = WORKERS.acquire().await.map_err(io::Error::other)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .map_err(|_| io::Error::other("Storage worker failed"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_ambiguous_or_remote_targets_without_echoing_the_url() {
        for url in [
            "mysql://tester@192.0.2.1/demo",
            "mysql://tester@127.0.0.1/",
            "mysql://127.0.0.1/demo",
            "mysql://tester@127.0.0.1/demo?socket=x",
        ] {
            let Err(error) = options(url) else {
                panic!("Invalid URL accepted")
            };
            assert!(!error.to_string().contains("tester"));
        }
        assert!(options("mysql://tester@127.0.0.1:3306/ripple_test").is_ok());
    }
}
