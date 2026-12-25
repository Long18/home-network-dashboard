# Security

## Scope

Home Network Dashboard is a local app. It talks to a modem on the LAN. It is not a cloud service.

## Rules for this project

- Bind local control surfaces to loopback only
- Keep modem session cookies and tokens in memory. After a successful login, the username and password may be stored in the OS keychain so the app can sign in again. Do not write passwords, cookies, or tokens to settings files, logs, crash reports, or Git
- Confirm before any action that can disconnect a device
- Re-read modem state after a write. Do not report success from the request alone
- Do not switch a modem from allowlist mode to denylist mode on the user's behalf
- Treat self-signed modem TLS as a local-LAN constraint, not as a reason to disable TLS for other hosts

## Reporting a vulnerability

Do not open a public issue for a security bug.

Use GitHub private vulnerability reporting on this repository: Security → Report a vulnerability.

Include the affected version or commit, reproduction steps, and impact. You should get an acknowledgement within a few days.
