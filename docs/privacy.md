# Privacy policy

What the OpenECraft programs, its public servers and its website do with your projects, your account and your personal data.

Last changed: 31 December 2026. This policy covers the editor (desktop and web), the parts manager, the
command line and MCP server, the parts server and the project server, the public services of the project and
the website [openecraft.org](https://openecraft.org).

In short:

- OpenECraft has no tracking, no analytics, no advertising and no automatic crash reports.
- Your projects stay where you save them. They leave your computer only through a function you use: a project
  server, a shared folder, a git repository, an AI service, a plugin or an export you pass on.
- You can draw, check and export without an account and without a network connection.

## Who is responsible

OpenECraft is an open source project maintained by Nils Schlemminger. The address and the email address are in
the [legal notice](https://openecraft.org/#legal) of the website; please send questions and requests about your
data there. The maintainer is responsible for the public services named below.

A parts server or project server that your company or someone else runs is the responsibility of its operator.
The maintainer of OpenECraft has no access to it and receives nothing from it. The operator's own notice is
behind *Privacy* on the web page of the server.

## What stays on your computer

| Data | Where | How long |
| --- | --- | --- |
| Projects, exports, parts databases you save | The files and folders you choose | Until you delete them |
| Recovery copy of the open project, local parts database, recently used projects, settings, templates | Your user folder; on Windows `%APPDATA%\OpenECraft` and `%LOCALAPPDATA%\OpenECraft` | Until replaced or deleted |
| History in a project folder: who changed what and when, with your login name or the name you set | The project folder; it goes along when you pass the folder on | Until you delete it |
| Chats with the AI assistant, at most 30 per project | Your user folder, not encrypted by OpenECraft | Until you delete the chat or newer ones replace it |
| Certificates and computers you trust | Your user folder | Until deleted |
| Sign-in tokens, access tokens and keys of AI services you let OpenECraft remember | Windows Credential Manager or the macOS Keychain | Until you sign out or remove them, or the server refuses them |

Passwords are not saved. On Linux and in the browser, tokens and keys last only until the program or the page
is closed. The command line writes a log file only when you name one (`OPENECRAFT_LOG`).

Uninstalling OpenECraft removes the programs, not your projects and not the data in your user folder: delete the
folders above and the saved sign-ins to remove everything.

## What is sent, to whom and when

Every service that is contacted receives the IP address of your connection. Beyond that:

| Recipient | When | What |
| --- | --- | --- |
| GitHub (update check) | When the desktop editor starts, unless you switch it off, and when you ask for it | The request for the latest release, and the download of an update |
| Public parts server of OpenECraft (preset) | When you open the data portal, start the parts manager, or search parts with the command line or an AI agent | Your searches and the parts you open |
| Parts server or project server you enter | When you connect, sign in or work with it | Your sign-in, your searches, the parts, projects and changes you save |
| EPLAN Data Portal, Autodesk Vault | When you connect them | Your sign-in or access token, your searches, the files you exchange |
| Identity provider of your company (e.g. Cloudflare Access, Microsoft Entra ID) | When a server asks for that sign-in | What you enter on its sign-in page in your browser |
| AI service you connect | When you send a request to the assistant | See [AI assistant and AI agents](#ai-assistant-and-ai-agents) |
| Git server of a repository | When you fetch, push or open a pull request | The committed project with the name and email address of your git settings |
| GitHub (bug report) | When you open the report in the browser and submit it there | The report as you see it; an issue is public |

These services have privacy policies of their own. Some of them process data outside the European Union.

## Project servers and parts servers

A server stores what its users save on it, so that a team can work together:

- **Accounts:** user name, role, groups, the profile an administrator or the user entered (full name, code, phone, email) and, for
  local accounts, the password as an Argon2 hash. With a company
  directory or Cloudflare Access, the name (which can be an email address) and the groups come from there. A
  sign-in ends after 30 days.
- **Projects and parts:** their content and files, with who created and changed them and when. A project server
  keeps the last 50 saves of a project (who, when, what); a parts server keeps the last 20 versions of a part
  unless the operator sets another limit, the favorites of a user and who suggested a part.
- **Sessions of a project server:** user, project, start, last activity, end and number of saves. The last 5000
  ended sessions are kept.
- **Failed sign-ins:** the user name and the IP address, in memory, forgotten an hour after the last attempt.

Other users who may see a project see who created it, who changed it last, who works on it and which pages they
have locked; signed-in users who have the same project open also see the profiles of each other. Administrators see the accounts and the session history. Who may see and change what is set by the
roles and grants of the operator ([access control](access-control.md)).

Deleting a project or an account on the server removes it there. Copies in backups, in session histories and on
the computers of other users are not removed by that; ask the operator.

## Public services of the project

The maintainer runs the website, the [web editor](https://editor.openecraft.org), the
[parts server](https://parts-server.openecraft.org) and the
[project server](https://project-server.openecraft.org) on a server rented from a hosting provider.

- **Access logs:** IP address, time, address requested (with the words of a parts search), result, referring page
  and browser. They serve the operation and the security of the services and are deleted after about two weeks.
  The server programs also log errors and changes, with the names of the user and of the part or project; these logs
  are deleted by size, the oldest first.
- **Accounts:** reading parts needs none. Working on the public project server does; it is meant for trying
  things out, not for confidential projects.
- **Backups:** made before an update of the services; the last five are kept. Data you delete stays in them until
  newer ones replace them.

The legal bases are the use you ask for (Article 6(1)(b) GDPR) and the legitimate interest in running the services
securely (Article 6(1)(f) GDPR). The data is not sold and not used for advertising.

## AI assistant and AI agents

The assistant does nothing until you connect a service: Anthropic, OpenAI, Google Gemini, Mistral, OpenRouter,
another service of your choice, a model on your own computer (Ollama, LM Studio), or the program of a subscription
(Claude Code, Codex, Gemini CLI).

- A request sends your message, the chat so far, what you attach (page, selection, check messages) and what the
  assistant reads from the project to answer. With a model on your own computer this stays there.
- The data goes directly from your computer to the service, under your account and its terms. The maintainer of
  OpenECraft does not receive it.
- Reading runs at once; a change of the project waits for your permission unless you allowed it before.
- An AI agent that uses the MCP server or the MCP endpoint of the editor passes what it reads to its own provider.
  The endpoint accepts only programs on your computer that have its token.

Do not connect an AI service to projects you may not pass on to it.

## Shared folders, git and plugins

- **Project folder on a network share:** the programs of the users connect directly to each other, encrypted. They
  exchange the names of the users and of their computers and the changes of the project; the host approves who joins.
- **Git and cloud folders:** whoever can read the repository or the folder can read the project and its history.
- **Plugins:** an external plugin is a program of its maker and runs with your rights. It can read your files and
  use the network; its maker is responsible for what it does with them.

## Web editor and website

The web editor, the web parts manager and the website set no cookies. The programs keep settings, projects and
chats in the storage of your browser; the website keeps calculated wiring there. Clearing the site data of the
browser removes it. The demos of the website run in your browser and send no project.

## Security

- The programs refuse unencrypted connections to other computers unless you switch that protection off, and show
  the code of an unknown certificate before they trust it.
- An update is checked against the checksums of its release.
- OpenECraft does not encrypt project files, chats or the data of a server. Use the encryption of your system and
  the access rights of your folders for confidential projects.

Please report a vulnerability as the [security policy](https://github.com/nilres/OpenECraft/blob/master/SECURITY.md) says.

## Your choices

- **Updates:** *Settings › Updates › Do not look for updates*, or the environment variable `OPENECRAFT_NO_UPDATE_CHECK`.
- **Servers:** enter another parts server instead of the preset one; without connecting to a project server no
  project is sent to one.
- **Sign-ins:** *Keep me signed in* (project server) and *Remember token on this computer* (EPLAN Data Portal) are
  off until you choose them. *Remember sign-in* (parts server) is on; clear it to sign in for the session only.
  *Sign out* and *Forget saved token* remove what was saved.
- **AI assistant:** remove a service or its key in *Settings › AI assistant*, delete chats in *Chats*.

## Your rights

Where the GDPR applies, you can ask the operator of a service for access to your data, for its correction, deletion,
restriction or transfer, and object to its processing. You can withdraw a consent at any time and complain to a
data protection authority. For the public services of the project, write to the address in the
[legal notice](https://openecraft.org/#legal).

## Changes of this policy

This document changes with the programs. Its address stays the same, and its earlier versions are in the
[history of the file](https://github.com/nilres/OpenECraft/commits/master/docs/privacy.md).
