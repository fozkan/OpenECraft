# Security Policy

## Supported versions

Security fixes go into the next release. Only the latest
[release](https://github.com/nilres/OpenECraft/releases/latest) is supported: please check
that the problem still exists there, or on `master`, before you report it.

## Reporting a vulnerability

**Please do not report a vulnerability in a public issue, a pull request or on Discord.**

Report it in private instead:

- on GitHub with [Report a vulnerability](https://github.com/nilres/OpenECraft/security/advisories/new)
  (tab *Security*), or
- by email to the address in the [legal notice](https://openecraft.org/#legal) of the
  website, with "OpenECraft security" in the subject.

A good report says

- which program is affected (editor, web editor, parts server, project server, parts
  manager, command line / MCP server, website), its version and the platform,
- what an attacker can do, and what they need for it (an account, a file the user opens,
  access to the network),
- the steps to reproduce it, with a small example file if one is needed. Please send no
  customer or employer data.

OpenECraft is maintained by volunteers, so there is no guaranteed response time and no
bug bounty. We tell you whether we can confirm the problem, work on the fix in private and
publish it with a release and an advisory, which names you if you like. Please keep the
details to yourself until then.

## What counts as a vulnerability

For example:

- a project, part or exchange file (`.oec`, `.oecz`, EDZ, DXF, DWG, STEP, PDF, …) that runs
  code or reads or writes files it should not when it is opened or imported,
- a way around the sign-in, the roles or the grants of the parts server or the project server,
- script injection in the web editor, the web pages of the servers or the website,
- a program of code mode that leaves its sandbox,
- passwords or tokens that end up in files, logs or answers of a server.

These are known and documented, not vulnerabilities:

- **External plugins** run with the rights of the user. Load only plugin folders you trust
  ([plugins](docs/plugins.md#external-plugins)).
- **The servers speak plain HTTP.** Keep them on `127.0.0.1` behind a TLS reverse proxy when
  other machines reach them ([parts server](docs/parts-server.md),
  [project server](docs/project-server.md), [access control](docs/access-control.md)).

A crash or a wrong result without an effect on security is a normal bug: please use the
[bug report form](https://github.com/nilres/OpenECraft/issues/new?template=bug_report.yml).

A vulnerability in a library OpenECraft uses is best reported to that library first; tell us
too if OpenECraft is affected by it.

## Testing

Test on your own installation. Please do not test against the public servers of the project
(`editor.openecraft.org`, `parts-server.openecraft.org`) in a way that disturbs others or
touches data that is not yours.
