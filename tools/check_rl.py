"""Run Ripple's RL integration suites on disposable Windows MySQL 8.4 instances."""

from check_calls import arguments, call_suite, run_isolated
from check_actions import suite as actions
from check_bot import suite as bot
from check_desktop import suite as desktop
from check_drafts import suite as drafts
from check_e2ee import suite as sealed
from check_groups import exercise as groups
from check_private import suite as private
from check_reset import suite as reset
from check_updates import suite as updates


def main():
    mysql_bin, binaries = arguments(__doc__)
    if not (binaries / "ripple-cli.exe").is_file():
        raise SystemExit("Build ripple-cli first")
    for name, options in (
        ("device updates", {"suite": updates}),
        ("private activity", {"suite": actions}),
        ("sealed messages", {"suite": sealed}),
        ("six-platform sessions and encrypted history recovery", {"suite": private}),
        ("groups", {"suite": groups}),
        ("social", {"social_only": True}),
        ("drafts", {"suite": drafts}),
        ("desktop", {"suite": desktop}),
        ("bot", {"suite": bot}),
        ("calls", {"suite": call_suite}),
        ("password reset", {"suite": reset}),
        ("login", {"replacement": True}),
    ):
        print(f"Running {name}", flush=True)
        run_isolated(mysql_bin, binaries, **options)
        print(f"Passed {name}", flush=True)


if __name__ == "__main__":
    main()
