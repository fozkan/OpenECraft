- **Built-in HTTPS for the servers:** the project server and the parts server serve
  HTTPS themselves with `--tls-cert` / `--tls-key` (or `tls_cert` / `tls_key` in their
  configuration files), or with a self-signed certificate they make once and keep
  (`--tls-self-signed`), whose fingerprint they log at every start. Plain HTTP behind a
  reverse proxy stays as before.
- **Require encryption:** the editor, the parts manager and the command line send plain
  `http://` only to this computer and refuse it to other servers with a message; it is
  on by default and switched off in *Settings › Servers › Advanced* (parts manager:
  *Advanced*; command line: `OPENECRAFT_REQUIRE_ENCRYPTION=false`).
