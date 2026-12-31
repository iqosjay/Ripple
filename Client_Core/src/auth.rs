use super::*;
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::{Zeroize, Zeroizing};

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncClient<S> {
    pub fn user_id(&self) -> i32 {
        self.id
    }
    pub fn account_email(&self) -> &str {
        &self.email
    }
    pub fn token(&self, refresh: bool) -> &[u8] {
        if refresh {
            &self.refresh
        } else {
            &self.access
        }
    }
    pub fn session_id(&self) -> &[u8] {
        &self.link.session
    }

    pub async fn request_code(
        &mut self,
        email: &str,
        op: &[u8],
    ) -> Result<rl::RegistrationCodeResponse> {
        self.email_code(email, op, false).await
    }

    pub async fn request_reset_code(
        &mut self,
        email: &str,
        op: &[u8],
    ) -> Result<rl::RegistrationCodeResponse> {
        self.email_code(email, op, true).await
    }

    async fn email_code(
        &mut self,
        email: &str,
        op: &[u8],
        reset: bool,
    ) -> Result<rl::RegistrationCodeResponse> {
        self.retry = 0;
        ensure(self.id == 0 && valid_email(email) && valid_uuid(op))?;
        let request = if reset {
            Input::PasswordResetCode(rl::PasswordResetCodeRequest {
                email: email.into(),
                operation_id: op.to_vec(),
            })
        } else {
            Input::RegistrationCode(rl::RegistrationCodeRequest {
                email: email.into(),
                operation_id: op.to_vec(),
            })
        };
        let code = match self.call(request).await? {
            Output::RegistrationCode(code) if !reset => code,
            Output::PasswordResetCode(code) if reset => rl::RegistrationCodeResponse {
                challenge_id: code.challenge_id,
                expires_at: code.expires_at,
                resend_after_ms: code.resend_after_ms,
            },
            _ => return Err(Status::Protocol),
        };
        if !valid_uuid(&code.challenge_id) || code.expires_at <= 0 {
            return Err(Status::Protocol);
        }
        self.retry = code.resend_after_ms;
        Ok(code)
    }

    pub async fn reset_password(
        &mut self,
        email: &str,
        code: &str,
        challenge: &[u8],
        op: &[u8],
        password: &[u8],
    ) -> Result<()> {
        ensure(
            self.id == 0
                && valid_email(email)
                && valid_uuid(challenge)
                && valid_uuid(op)
                && std::str::from_utf8(password).is_ok_and(valid_password)
                && code.len() == 6
                && code.bytes().all(|b| b.is_ascii_digit()),
        )?;
        self.call(Input::ResetPassword(rl::ResetPasswordRequest {
            email: email.into(),
            operation_id: op.to_vec(),
            code: code.into(),
            challenge_id: challenge.to_vec(),
            password: password.to_vec(),
        }))
        .await?;
        Ok(())
    }

    pub async fn register(
        &mut self,
        email: &str,
        code: &str,
        challenge: &[u8],
        op: &[u8],
        password: &[u8],
    ) -> Result<()> {
        ensure(
            self.id == 0
                && valid_email(email)
                && valid_uuid(challenge)
                && valid_uuid(op)
                && !password.is_empty()
                && code.len() == 6
                && code.bytes().all(|b| b.is_ascii_digit()),
        )?;
        self.call(Input::Register(rl::RegisterRequest {
            email: email.into(),
            operation_id: op.to_vec(),
            code: code.into(),
            challenge_id: challenge.to_vec(),
            password: password.to_vec(),
        }))
        .await?;
        Ok(())
    }

    fn identify(
        &mut self,
        account: Option<rl::Account>,
        session: Vec<u8>,
        expected: Option<&str>,
    ) -> Result<()> {
        let account = account.ok_or(Status::Protocol)?;
        let id = account.profile.ok_or(Status::Protocol)?.user_id;
        if id < 10000
            || (self.id != 0 && self.id != id)
            || !valid_email(&account.email)
            || expected.is_some_and(|email| email != account.email)
            || !valid_uuid(&session)
            || (!self.link.session.is_empty() && self.link.session != session)
        {
            return Err(Status::Protocol);
        }
        self.id = id;
        self.email = Zeroizing::new(account.email);
        self.link.session = session;
        Ok(())
    }

    fn accept(&mut self, value: Option<rl::Session>, expected: Option<&str>) -> Result<()> {
        let session = value.ok_or(Status::Protocol)?;
        let access = Zeroizing::new(session.access_token);
        let refresh = Zeroizing::new(session.refresh_token);
        if access.len() != 32 || refresh.len() != 32 {
            return Err(Status::Protocol);
        }
        self.identify(session.account, session.session_id, expected)?;
        self.access = access;
        self.refresh = refresh;
        Ok(())
    }

    pub async fn login(&mut self, email: &str, password: &[u8]) -> Result<()> {
        ensure(self.id == 0 && valid_email(email) && !password.is_empty())?;
        let Output::PasswordLogin(v) = self
            .call(Input::PasswordLogin(rl::PasswordLoginRequest {
                email: email.into(),
                password: password.to_vec(),
            }))
            .await?
        else {
            return Err(Status::Protocol);
        };
        self.accept(v.session, Some(email))?;
        self.private = Default::default();
        self.publish_key().await
    }

    pub async fn resume(&mut self, access: &[u8]) -> Result<()> {
        ensure(self.id == 0 && access.len() == 32)?;
        let Output::ResumeSession(v) = self
            .call(Input::ResumeSession(rl::ResumeSessionRequest {
                access_token: access.to_vec(),
            }))
            .await?
        else {
            return Err(Status::Protocol);
        };
        self.identify(v.account, v.session_id, None)?;
        self.publish_key().await
    }

    pub async fn refresh(&mut self, refresh: &[u8], op: &[u8]) -> Result<()> {
        ensure(refresh.len() == 32 && valid_uuid(op))?;
        let Output::RefreshSession(v) = self
            .call(Input::RefreshSession(rl::RefreshSessionRequest {
                operation_id: op.to_vec(),
                refresh_token: refresh.to_vec(),
            }))
            .await?
        else {
            return Err(Status::Protocol);
        };
        self.accept(v.session, None)?;
        self.publish_key().await
    }

    pub(super) fn clear_session(&mut self) {
        self.delivery = None;
        self.private = Default::default();
        self.access.zeroize();
        self.refresh.zeroize();
        self.link.session.clear();
        self.id = 0;
        self.email.zeroize();
        self.link.inbox = false;
        self.link.groups = false;
        self.link.profiles = Default::default();
        self.link.actions = Default::default();
        self.link.calls = Default::default();
    }

    pub async fn logout(&mut self) -> Result<()> {
        self.call(Input::Logout(rl::LogoutRequest {})).await?;
        Ok(())
    }
}

impl Client {
    pub fn user_id(&self) -> i32 {
        self.inner.user_id()
    }
    pub fn account_email(&self) -> &str {
        self.inner.account_email()
    }
    pub fn token(&self, refresh: bool) -> &[u8] {
        self.inner.token(refresh)
    }
    pub fn session_id(&self) -> &[u8] {
        self.inner.session_id()
    }
    pub fn request_code(&mut self, email: &str, op: &[u8]) -> Result<rl::RegistrationCodeResponse> {
        self.runtime.block_on(self.inner.request_code(email, op))
    }
    pub fn request_reset_code(
        &mut self,
        email: &str,
        op: &[u8],
    ) -> Result<rl::RegistrationCodeResponse> {
        self.runtime
            .block_on(self.inner.request_reset_code(email, op))
    }
    pub fn reset_password(
        &mut self,
        email: &str,
        code: &str,
        challenge: &[u8],
        op: &[u8],
        password: &[u8],
    ) -> Result<()> {
        self.runtime.block_on(
            self.inner
                .reset_password(email, code, challenge, op, password),
        )
    }
    pub fn register(
        &mut self,
        email: &str,
        code: &str,
        challenge: &[u8],
        op: &[u8],
        password: &[u8],
    ) -> Result<()> {
        self.runtime
            .block_on(self.inner.register(email, code, challenge, op, password))
    }
    pub fn login(&mut self, email: &str, password: &[u8]) -> Result<()> {
        self.runtime.block_on(self.inner.login(email, password))
    }
    pub fn resume(&mut self, access: &[u8]) -> Result<()> {
        self.runtime.block_on(self.inner.resume(access))
    }
    pub fn refresh(&mut self, refresh: &[u8], op: &[u8]) -> Result<()> {
        self.runtime.block_on(self.inner.refresh(refresh, op))
    }
    pub fn logout(&mut self) -> Result<()> {
        self.runtime.block_on(self.inner.logout())
    }
}
