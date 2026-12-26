# Collaboration

How several people work on one project: the four modes, co-authoring, a host on a network share and mark-up through the server.

| Mode | Runs | Storage |
| --- | --- | --- |
| Solo | Engine in the app | Project folder |
| Shared folder | The app of the first user to open the project hosts it for the others | Project folder on a network share |
| Team server | One server program on a machine in the network | A project folder per project |
| Enterprise | Several nodes, workers for heavy jobs | Project folders |

Co-authoring works as in Microsoft 365 or Google Docs: one server process per open project puts every operation in
order and sends it to everyone; each client applies its own edits at once and rolls back the rare one the server
rejects.

- **Object locks** ([ADR 0016](../adr/0016-object-locks.md)): an edit that starts (a drag, a grip, a text edit, a
  property dialog) locks the objects it changes in the writer's lock table, by ObjectId. Others see them marked and
  cannot edit them until the edit ends, the holder disconnects or a 30 s lease runs out; an operation on an object
  another client holds is rejected with the holder's name. Locks belong to objects, not files: two people edit
  different symbols of one page at once, and the writer writes the page file with both changes.
- **Conflicts per property:** edits made offline and replayed later, branches and git merges never conflict on
  different objects or properties. For the same property the user decides, in every mode: a replay or merge shows
  both values per object and property, and in live editing, where locks make it rare (a lease that ran out, an
  edit made without a lock), the writer holds the later edit back and shows its author both values; the author
  decides which stays.
- **Deleted objects:** an edit to an object someone else has deleted is rejected, and its author is told.
- **Automatic names are given by the host.** An operation that needs the next free device tag, wire number or page
  number asks for it, and the host fills it in when it puts the operation in order. Two people inserting a contactor
  at the same moment therefore get `-K5` and `-K6`, not two `-K5` that would be merged into one device.
- **Presence and offline:** live cursors, selections and locked objects; offline edits are replayed on reconnect;
  bulk operations lock every object they touch or are refused; released revisions are write-protected.
- **Client numbers:** each user, device, agent or branch that joins gets the lowest unused one (section
  [IDs](ids-and-names.md#ids)), so offline edits never collide.
- **Protocol:** versioned WebSocket messages `Join`, `Ops`, `Ack` / `Reject`, `Broadcast`, `Presence`, `Results` and
  `Fetch`. Today's page-lock server keeps working until co-authoring ships.

## Collaboration on a network share

Several people can work on one project folder on a network share without a server. The app of one of them hosts the
session, as the team server would; the others join it.

1. **Host.** The first user to open the project becomes the host. Their app writes a session file into the project
   folder with its address, port, a session key, the fingerprint of its certificate and a heartbeat time it renews
   every few seconds.
2. **Guests.** Whoever opens the project next reads the session file and connects directly to the host over the
   local network, with the protocol of the team server. Each guest gets its own client number.
3. **One writer.** Only the host writes the project's files and operation journal on the share
   ([ADR 0015](../adr/0015-json-project-store.md)); guests never write them. The host also holds the object locks.
4. **Editing.** Guests see their own edits at once; the host puts every edit in order and sends it to all.
   Conflicts on one property are decided by the user, as on the server. Others' edits arrive within 1 to 5 ms on a local network.
5. **Handing over.** When the host closes the project, it hands the role to a connected guest, which already holds
   the current state and takes over writing.
6. **Host crash.** When the heartbeat is older than the lease (2 minutes by default), a guest takes over: it finishes or rolls back the
   old host's save journal, replays its operation journal (each edit reached the share before the old host confirmed
   it; the new host keeps whichever is further, that journal or the edits it received), and guests resend the edits the old host had not
   confirmed. The old host's locks end with it.
   - The host keeps its session file (`.session/<n>.json`, `n` the session number) current, so whoever takes over knows where it stands: host
     computer, user and client number, session number, start time and last heartbeat, the number of the last
     folded operation and the current journal segment, whether a save is in progress and which files it names,
     the address guests connect to, and the app version. A takeover appends who took over from whom, when and why.
     The session is a lease kept in files only, never in locks of the file server ([ADR 0008](../adr/0008-network-share-collaboration.md#review-2026-12-03-file-lease)):
     the host renews its file every 15 s, and a guest takes over by creating the next number with exclusive create
     once the lease has expired, so two guests trying at once get one winner.
   - Every takeover raises the session number. A host lists `.session/` before every save and every renewal; when it finds a higher number than its own,
     for example after its network came back, stops writing at once and rejoins as a guest, so two hosts never
     write at the same time.
   - Checking the number is not enough on its own: a host that stalls after its check (a paused virtual machine, a
     long garbage collection of the file server) can still finish a write after the takeover, and an atomic rename
     does not stop it. Saves are therefore staged in `.save/<n>/`, and a new host first moves the old host's staging
     folder aside, so a host that wakes in the middle of a save has nothing left to rename; the new host finishes
     the save from the folder moved aside, by the save journal and the hashes of the files, and a guest or a tool
     that only reads leaves it to the new host (built with 3.26 PR 5c,
     `store::fold::apply_staged`, [storage.md](storage.md#storage)). Item
     [5.11](../roadmap/phase-5-co-authoring.md#5-11) proves it by failure tests on Windows Server, Samba and a NAS: a host
     stalled in the middle of a save, or a laptop that sleeps and wakes, cannot change a file after a guest took over.
7. **Permanent owner.** A project can name one machine that hosts whenever it runs, such as the lead engineer's
   computer or an always-on workstation. Others then join it.

**Safety.** Only people who can read the share can read the session key and join. The connection is encrypted, and
guests check the host's certificate against the fingerprint in the session file, so no other machine can pose as
the host. Built so far (3.26 PR 5d, `store::share`) without a certificate: host and guest each prove that they know
the key of the session file before a request passes, without sending it, and then the device key of their user on
their computer; every message is encrypted with keys made for its connection alone (forward secrecy) and carries a
keyed hash. See [Security of the connections](#security-of-the-connections) for what this protects and what it does
not.

### Security of the connections

The connections of a share and of one computer (`store::share::wire`, `store::local`) are built against this threat:
a machine on the same network that cannot read the share must not read or change the operations it carries, pose
as the host or a guest, or replay what it recorded; a person who may only read the share must not change the
project through the host; and who may read the share may ask to join, but the host's user decides who does.

**Trust model: share access lets a computer ask to join; the host approves every join to edit and each new reader;
comparing the code is optional.**

- **The key and the random numbers of the handshake come from the operating system** (`getrandom`, in the browser its
  `crypto.getRandomValues`). When it gives none, nothing is hosted. The random numbers of `uuid::random` (the hash
  seeds of std) are kept for names that are not secret.
- **The handshake** (`OECSHARE/4`): the guest sends the protocol, the host a random number and the public half of an
  X25519 key pair made for this connection alone, the guest its own of both and its proof of the key, and only then
  the host its proof: a host answers nobody who does not hold the key with anything keyed by it, so a scanner gets no
  hash of the key to guess against. Proofs and keys are keyed BLAKE3 hashes of the transcript (protocol and version,
  both random numbers, both public halves), so a changed version or a recorded handshake fails. The keys of the
  connection also take the secret both sides agree on with X25519, which neither sends and both forget with the
  connection (**forward secrecy**: a copy of the session file read later decrypts nothing that was recorded; a
  public half that agrees on nothing is refused). Then, sealed, each side proves its **device key** over the
  transcript: an Ed25519 key of its user on its computer, kept in the program's local data
  (`%LOCALAPPDATA%\OpenECraft\data\share-device.key`, elsewhere the data folder of the user), never on the share.
  It is written whole or not at all, and one program of the user at a time makes it. A file there that holds no key is moved aside to
  `share-device.key-<16 digits>` and a new key made; when the file can be neither read nor made, the key is one of this run alone,
  which the window Known computers and `share_requests` (`host_key_problem`) say.
  A proof made for another connection fails. The whole handshake has one deadline of 3 seconds, not one per read. A host that refuses a
  guest's proof answers with random bytes where its proof would be, so the guest tells a wrong key from a
  connection the host cut off or closed (tried again, see below: nothing was sent yet).
  A wrong key means that the program at the host's address is not the host the guest joined (a new host at its
  port): the guest keeps its transactions, takes the host for gone after a few tries in a row and reads the session
  file again to join the one that is.
- **The messages**: per direction a cipher key and a hash key derived from the key and the transcript; each message
  is encrypted with the BLAKE3 output of its number and carries a keyed hash of its number, length and bytes. Its
  length is checked by a hash of its own before the message is read, and the message is read as it arrives: a
  changed length costs the host no memory and no wait. A request is two messages: a head with its version, its length
  and, for a transaction, the admission (below), then the request. Until the admission holds, the host reads no
  message longer than 64 KiB, so a holder of the key alone cannot make it keep a long one in memory (see "Approval comes before the request is read"). A message has one
  deadline: a minute for its length to come, then a minute and a second per MiB for the rest, however it trickles in.
- **Writing needs more than reading.** The key lies in a file of the share, which everyone who may read the folder
  reads. A guest therefore also writes an admission into `.session/guests-<n>/` (a random name, the public half of its
  device key) and sends the name with every transaction; the host takes it only on a connection whose other end
  proved that key, so nothing secret crosses the network and a name sent is worth nothing on another connection. The
  host reads the file again after 5 seconds, so that an admission removed from the folder admits nothing more from then on; only one that
  is gone or names another key admits no more: while the share cannot give the file (a reconnect), the host keeps
  what it read before, or answers nothing when it never read it, and the guest sends the transaction again. A program
  keeps the id of its admission while it runs and has the project open, also when it joins the next host of the
  folder, and removes the file when it closes the project. It writes it only once it
  changes the project: a commit of git or a command line run that only reads leaves none. A fold needs none (it
  writes only what the host journaled), nor following the host: who may only read the folder follows the host and
  reads the files after a fold, and its changes are answered as not admitted, told once and taken back by reading the
  files again, never sent again. One computer does the same in `.session/guests-local/`, emptied by every host that
  starts and removed with it: a user of a terminal server who may only read the folder reads `local.json` too.
- **The connections that have not proved the key** take at most 2 of one address (an IPv6 network of 64 bits counts
  as one) and 16 in all of the 64 the host serves, counted before a place is taken. A new one beyond either cuts off
  the oldest that is older than half a second instead of being refused, so that slow handshakes of machines without
  the key do not keep out a guest; when all are younger it is closed at once, so that peers that reconnect fast cut
  off no guest whose handshake began. A connection cut off counts until its thread ends: an address holds at most 4
  places however fast it reconnects, all of them at most 32. Once proved, an address of the network holds at most 32
  connections, half of the 64: two for each of the 16 guests of a terminal server. The next are closed after the
  handshake. A guest whose connection is closed before the host's first word
  takes the host for busy, not for gone: nothing of its request was sent, and it tries again up to 11 times in about
  4 seconds, waiting longer each time, by a random part so that guests sent away together do not come back together. On one computer, where every program comes from
  127.0.0.1, the bound of 16 in all holds as well, so another user of a terminal server without the key holds no more
  than 16 places. The host listens on the address it names in the
  session file only, not on every network of its computer.
- **A guest is bound to one host.** The session file names the public device key of the host's user on its computer.
  Every request is a connection of its own, and on each of them the guest compares the key the other end proved with
  that one right after the handshake: another device at the host's address, although it holds the key of the session,
  gets not even the head of a request, and nothing it sends reaches the project. A host after a takeover has a session
  file of its own and is recognised (below) as a new one.
- **The host's user lets each computer in.** A request of a computer the host has not let in waits: the host's
  window shows "A computer asks to join *project* as editor" (or reader) with a code of six digits, and the
  guest shows the same code while it waits, also when it only opened the project and changed nothing yet; comparing the two is optional. The names are what the other computer says:
  at most 64 characters, without control characters, those that turn the direction of the text, invisible ones, and the brackets and quotes the
  program puts around names. They stand in fields of their own, and what the program found out (known since, not met before, a warning) in a line of its own,
  so that a name such as "Ann, known since 2024" is not taken for it. The
  window does not block the editor, and its buttons answer half a second after a request appeared, so that a click meant
  for something else approves nothing. Approve lets the computer in; Deny keeps its key out for a minute, and shows no
  request of a key not met before from its address in that time: such a guest was not denied itself, so it waits with its changes. A guest opened to edit sends its
  admission with every request, so the host asks **once**, as editor, at its first request. An editor is asked for **each time it
  joins**, also on a computer approved before, and when a reader asks to change the project: the approval is for the
  device key and the admission together, so another run of the program, or the project closed and opened again, asks
  again, a connection lost meanwhile does not, nor the host that lost the folder for a while and hosts it again.
  Another key that shows the same admission gets nothing by it. An approval is never written down, makes no remembered
  reader, and ends after 5 minutes without a request (an editor window asks all the time; an MCP server or a computer that sleeps for longer is asked for again), when the host sees that its admission ended (when it is shown,
  or the next computer waits), or when the host's user ends it in Collaboration > Known computers. Admission and approval are checked again once a change has arrived, the approval
  when the host takes it to apply it: a change whose bytes were still under way when the stay ended, or that waited for a busy host, is not done. A reader is remembered for the project (removable in
  the same window). One request waits per address and at most 4 in all, those begun and not finished counted too; one whose
  guest stopped asking goes after 15 seconds. A program of the **same user on the host's computer** (the same
  device key: an MCP server, a command line run, a second window) is never asked; another user of a terminal server
  is asked like any guest. An agent of a guest acts through its guest's session and connection.
- **A host without a window** (an MCP server) tells the agent of each request, with the names marked as claims and what the known computers warn of;
  `share_requests` lists them and `share_deny` keeps one out. `share_approve` is refused to an agent unless the setting
  `OPENECRAFT_AGENTS_APPROVE_JOINS=true` allows it (off by default). The user of such a host approves in a terminal:
  `openecraft-cli share_requests --project <folder>`, then `openecraft-cli share_approve --project <folder> --code "123 456"`.
  The run joins the host as a program of the same user, and the host takes the answer only on a connection that proved
  its own device key.
- **Approval comes before the request is read.** A request is a head of at most 64 KiB (its version, length and
  admission, and whether it changes the project), on which the host answers before the rest is sent: go on, not let in,
  or not admitted. The request itself is sent and read only after "go on", so a computer that waits makes the host hold
  no long message, and the first change of an honest guest, however long, arrives once it is approved. Before "go on" a guest
  takes no other answer than that it waits, is denied, not admitted or refused, and it keeps the key of a host as met only
  after "go on" and its own user's confirmation.
- **The code of a request** is a short authentication string of the commit-then-reveal kind. With *H* a BLAKE3 hash of
  its own label over both proved device keys and the admission the guest names (none for a reader):
  1. the guest draws a random 256-bit number *g* and sends the commitment *c* = H("commitment", *g*);
  2. only then the host draws its number *h*, new for each request, and sends it;
  3. the guest sends *g*; the host checks it against *c* and drops the request when it does not fit;
  4. both compute H("code", *g*, *h*) modulo 1,000,000 themselves. No code is ever sent.

  The guest fixes *g* before it learns *h*, and the host gives *h* before it learns *g*, so neither can look for a value
  that gives a code it wants, and a device key made beforehand is of no use: the code depends on a number the other side
  draws afterwards. A program between the two has a request of its own on each side, with a key of its own, and has to
  give the guest an *h* before it learns the guest's *g*, and the host a *c* before it learns the host's *h*: the two codes are
  independent, and two of them are equal once in a million. **The tries are few:** each number a host gives counts, also when the
  request is abandoned before step 3; it gives at most 6 in a minute to all guests together, and an address that
  does not finish a request gets no other number for a minute. A guest takes no more than 6 in a minute either: all
  connections, windows and rejoins of one running program together, whatever host they name. A program
  that tries without a pause from many addresses can hold 4 codes of the host against each of the 6 of the guest, and
  6 new ones of the host against the one the guest shows: at most 30 pairs, a chance of 30 in a million a minute,
  about 2 % after ten hours without a pause, in which the guest's screen shows a new code every ten seconds. (A program that
  has several projects of the share open shows a code for each; the 6 new ones of the host then meet each of them. Every run of the command line
  counts for itself.) From one
  address it is one code of the host at a time, and a denial ends the tries for a minute.

  While a request waits, the guest names it by *h* on each new connection, so the code stays the same on both screens;
  a request that ended (approved, denied, not asked for any more) and one for another role get fresh numbers and a fresh code. The code is
  only what people compare or type: approving, denying and ending act on the exact request (device key, admission, role
  and *h*), and a request whose code is already on the screen is begun again with other numbers instead of being shown.
- **Known computers, on both ends.** Each side keeps the device keys it met, by user, each with its computer and when
  it was first and last met (`share-known.json` beside the device key). A key met before under the same names shows its user as known
  since then; one that shows another user or computer than before is a warning with the name it was met by (approving or confirming it records the new name); a known user on a computer of a new name is a mild note; another key under a user and computer met
  before, or under a name that only looks like one (`0` for `O`, `l` for `I`, case, spaces), is a warning to
  double-check the code: "This is not the computer you connected with before as *name*" at the host, "The host
  *name* has a different key than last time" at the guest. A list that cannot be read is no empty one: every
  computer is then a warning. One that holds no list (a power cut) is moved aside to `share-known.json-<16 digits>` when the next key is added, which
  starts a new one; one that cannot be opened at the moment is left as it is, and nothing is added. The list is flushed to the disk and changed by one program at a time. A guest in the editor sends nothing to a host with such
  a warning until its user confirms "Join *host* as editor? Compare the code first" (its key, when the host has nothing
  to ask and so there is no code); a known or new host takes no
  click. The confirmation is for that device key alone. A program without a window (command line, MCP) is held the same way and fails with the
  host's **device key**, 64 hexadecimal digits: the code is new for each request, so it cannot be given to the next run. Its user compares the
  key with the one the host shows (Collaboration > Known computers, `host_key` of `share_requests`) and confirms it with
  `--confirm-host <key>` (or `OPENECRAFT_CONFIRM_HOST`), an agent with `share_confirm_host` only
  where the setting `OPENECRAFT_AGENTS_CONFIRM_HOST=true` allows it (off by default: the tool refuses and the agent
  asks its user). The editor's MCP endpoint does not offer the tool; its user confirms in the dialog. Approving adds the key; the old one stays until it is removed. A user may have several keys (computers).
- **The journal** names the device beside the author: the line of a guest of another user carries the author it claims and the first 16 digits of the
  device key it proved, `Ann [1f3a…]`.
- **Links in the folder.** Whoever may write to the share can put a link or a junction where the host makes a folder or
  a file under `.session` and `.save`. The host removes the link itself, never what it leads to, and makes its own folder; one
  that cannot be removed is an error. Every file it writes there is made anew under its name (an existing one is removed first), never opened, so neither
  a link nor a second name of another file is written through. It deletes no folder with what it holds: from the folders of
  admissions and of old fences it removes the files with the names it makes itself (16 hexadecimal digits; `w<i>`, `r<i>`,
  `fold.json`), then the folder when it is empty. What others put there stays: a leftover in such a folder keeps no host from
  starting, and a file in the place of a folder of the host, or a fence made beforehand with folders in it, is moved aside to `<name>-<16 digits>`. The files of sessions (64 KiB) and admissions (128 bytes) are
  read only when they are plain files of at most that length (no named pipe, whose reading would not end), an admission without holding up the other guests;
  so are the folded number and the cuts of the journal (4 KiB). A named pipe among its segments is passed over.
- **Handing over** empties the key of the session file. **One computer** uses the same handshake on 127.0.0.1 with
  the key of `.session/local.json`, which names its computer: a program never sends the key to whoever listens at a
  port, and a session file of another computer (whose lock a share shows) is not joined.

Limits:

- **The key of the session file is a shared secret.** Whoever reads it can ask to join, and, standing between a
  guest and the host on the network, relay their connections. It cannot pose as the host without changing the device key in
  the session file, which takes the right to write to the folder; then the two screens show different codes, and a
  computer it presents is one the host's user has to approve. Where the network is not trusted, comparing the code
  is what tells; a share whose traffic is not encrypted (SMB without encryption, NFS without `krb5p`) also shows
  the files themselves to the network.
- After a damaged list of known computers was moved aside, the computers it held are new ones until they are met again.
- The paths of the folder are opened by name. Who may write to the folder and swaps a folder of the host for a junction in the very moment
  the host works in it can still have files of the names above removed or written behind it, with the rights of
  the host's user, and who swaps a file for a named pipe between the check and the reading can still hold up the program that reads it, as can a named pipe in the place of a file of the journal's history.
  The lock files (`.lock`, those of the journal) are opened without that check. A link in the place of a file of the project itself (`project.json`, a page) is followed when the project
  is saved, on a share as on one computer.
- Who may write to the folder can also damage the project or keep it from being opened, for example with a session file of a
  high number, as with any file of a share.
- The device key is a file of the user's local data, readable by that user and an administrator of the computer;
  the operating system's credential store is not used yet. Names of users and computers are what the other side
  says; only the key is proved.
- Who may write to the folder can replace the session file, its device key included, and so send guests to another
  host. That host is recognised like any other: a name met before under another key is a warning, a new name is not.
- The setting for agents binds the tools of the MCP server, not a program an agent starts in a terminal of its own: an
  agent that may run commands as the user can run the command line as the user.
- Whoever may read the share can use up the 6 numbers of a minute, or the 4 requests that wait at once, and so delay the request of
  another computer for as long as they go on: two people on two addresses are enough for the numbers. The host's user sees their
  requests; computers let in before are not held up. A session file that names a false host uses up the 6 numbers of a guest's program the same way. The
  guests of one terminal server or NAT share an address: their requests are shown one after the other, and with the 6 numbers of a minute a host lets in at most 6 new computers a
  minute (16 guests that all join after a takeover: about 3 minutes; they keep their changes meanwhile). A host on one computer
  counts another user of that computer by its key, not by an address, which every program there shares.
- An approved editor may change everything of the project, as if its user sat at the host. The names in a project never
  lead a file of its folder elsewhere. The path of a reference drawing may name any file, as in every project file: the panel
  looks whether it is there, and it is read only when the user reloads the drawing.
- The journal does not yet tell a step of a guest's agent (MCP) from one of its user.
- **Clocks.** The lease keeps the time of the share, not that of the computers: a program takes it from a file it
  makes there (`lease::share_now`), so a computer whose clock is wrong neither takes a folder over early nor looks
  alive for longer. As a second line the host compares, after each renewal, the time the share gives its session file
  with the heartbeat it wrote, and confirms no guest's transaction while they differ by more than a quarter of the
  lease (`Held::off_clock`; the guest keeps it and sends it again); the host's own steps are sent to a new host
  anyway. A share that gives no time lets nobody take over from a host that has not handed over. Whether
  Windows Server, Samba and a NAS give a reader on another computer the current listing and times is tested in
  roadmap [5.11](../roadmap/phase-5-co-authoring.md#5-11), not yet.
- A session file left by a host that crashed keeps its key until the next host removes it.
- The key stays in memory as text in some places (session files, announcements) and may end up in a crash dump; the
  key itself and the keys of each connection are overwritten when they go, and the requests a host has not answered
  are counted by a name of the key.
- A connection that proved the key is kept for a minute without a request; only holders of the key can keep one
  open, 32 of one address: the holders of two addresses can take all 64 and keep new guests out while they do.
- The handshakes are not authenticated before they end: a machine with more than 8 addresses (or IPv6 networks of
  64 bits) that opens new handshakes faster than every half second on each of 16 places keeps a guest's new
  connections out while it does (the guest finds no host and joins again, its transactions kept); so does a machine
  that floods from the address a guest shares with it (the same computer, the same NAT). A guest whose handshake
  began is not cut off by it.
- Who may only read the folder can still make the host fold (it writes only what the host journaled, at the cost of
  the share's time) and follow it. An admission removed from the folder admits nothing more after at most 5 seconds;
  one left by a program that crashed stays until the next host removes its session's folder (one per program that
  changed the project, not per run that only read).
- One computer: a program on a computer without a name (macOS) cannot tell a session file of another such computer
  from its own; it connects to its own 127.0.0.1, where only a holder of the key is believed.

**Built (3.26 PR 5d).** An editor that opens a folder on a share (a `\\server\share` path, a mapped drive, a network
mount on Linux) claims the `.session/<n>.json` lease instead of `.lock`: the first hosts and writes its address and
key there, with a heartbeat renewed by a thread of its own; the next ones join it over the network with the requests
of one computer ([below](#several-programs-on-one-computer)), sealed. A program that would take `.lock` joins a host
that holds the lease, and one that would claim the lease joins a program that holds `.lock`. The host puts every
transaction on the share before it publishes or confirms it and checks the lease before and after. A host that
closes hands over at once; a guest, or the next program that opens the folder, takes over once the heartbeat is
older than the lease, replays the old host's journal up to its last complete line and records that point
(`journal/<client>-<session>.cut`, at least the number the files hold): lines the old host writes later are never read.
It does so for every host before it whose session file is still there, since the last one may have gone before it read
or saved what it took over; a point recorded once stays. The old host, once it notices,
answers its guests nothing (they take their transactions to the new host), closes its listener and follows the new
host by itself, sending it the steps it journaled after that point, or, when there is none, all those the files lack.
A new host that cannot read a segment of the journal or record that point records nothing and does not host: the
editor names the file and tries again until it can be read. The record stays when the
old host's journal goes, since the share is not trusted to show whether its program still runs. Without the lease
nothing fences a write, so an editor that can neither host nor join the folder (the share fails for a moment)
writes nothing to it and tries again every 2 seconds; a check of the lease that fails for a moment answers a guest
nothing, so it sends its edit again instead of losing it. A transaction carries a name its program gave it
(`Txn::sent`, kept in its line of the journal), so a host that holds it already, itself or from the host before,
answers that it has it: it is not applied twice, the edits queued behind it go on, and the guest reads the files
again. A line that only names what an edit set whole does not count for a new host: its replay cannot apply it. The session file names the lease of its host, which
every program waits for. A guest waits seconds, not minutes, for a host whose computer went without a word (no
reset comes over a network), and a closing window at most 5 seconds; a machine without the key holds at most 4
connections of the host in the handshake, 2 of them going. Left for later: the guests that cannot reach the
host opening read-only, the permanent owner, the check-out, an MCP server or command line run that hosts a share,
and the tests of 5.11 on Windows Server, Samba and a NAS.

**When guests cannot reach the host,** for example behind a firewall, they open the project read-only and are told
why. A user who works alone can also check the project out: the project is locked for others, edited in a local
working copy at local speed, and written back to the share as one complete replacement on closing. The check-out is
a lease like a host's, so a laptop that crashes while it holds one locks the others out only until the lease expires.

**Cloud-synced folders** (OneDrive, Dropbox, Google Drive) cannot create a file exclusively across computers and copy files late,
so they serve one user at a time; the editor warns when a project in such a folder is opened for a shared session
([storage.md](storage.md#interchange)).

## Several programs on one computer

Two programs may open the same project folder on one computer: the editor and an AI agent through the command line
or MCP, two editor windows of different installs, or two tabs of the web editor. The same rule as on a share applies,
with the same protocol over a local connection, so there is always one writer:

- **The first program to open the project is its host.** It holds `.lock` with an exclusive lock of the operating
  system (on a local disk only; on a network share the `.session/` lease is the only guard) and writes its session
  file with a local address. In the browser the first tab is the host and
  holds the project's OPFS files.
- **The next program joins as a client.** It reads `.session` and sends its operations to the host, which puts them
  in order and writes them; it never writes the files. A command line run that finds a host does the same, so an
  agent's edits appear in the open editor at once. Browser tabs reach the host tab through a channel of the browser.
- **Handing over.** When the host closes, a connected client takes over writing, as on a share; when the host
  crashes, its lock ends with it and the next program takes over and replays the journal.
- Before item [5.14](../roadmap/phase-5-co-authoring.md#5-14) brings live agents, a client that cannot join opens the
  project read-only and says why.

## Working sections and subprojects

Resolves [AG-21](../roadmap/decisions.md#d-ag21). As in EPLAN, a project is divided into working sections by filter schemes ([E-01-140](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md)); a subproject is the part of a project one person works on ([E-01-131](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md)).

- **Working section.** A saved filter: a view definition with a root kind and a filter, stored in the project ([views](queries.md#views)). It holds no list of members; the filter is evaluated on the objects. Any structure identifier or property can be a criterion (trade included), and a section with an empty filter is allowed. The section table shows, per section, whether it overlaps another, its editors and who holds it ([E-01-143](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md)); overlap is a query over two filters. Built for pages, devices and cables: a `ViewDef` with `working_section`, evaluated by `openecraft_core::working_sections` ([plan 2.39](../roadmap/plans/2-39-working-sections.md)); it names the branch that holds a section, not its editors yet.
- **Edit rights.** A grant is (operation kind, section) for a user or role. The host checks an operation against it when it puts the operation in order: an operation is allowed if every object it touches is in a section the grant names. The check reads the object's state before and after the operation, so an edit cannot move an object out of the section's reach unseen. A refused operation is rejected with the reason, as other rejections. Built for the project server (`openecraft_core::collab::SectionRights`, [rules](../access-control.md#rights-on-a-working-section)): it takes whole projects, so it derives the operations of a save by comparing it with the stored project, and one refused operation refuses the save.
- **Export scope.** An export, a report or a backup may be limited to a section; the same filter selects the objects. Built for the page exports and the reports; a backup is not limited yet.
- **Subproject.** A branch limited to a section ([branches](operations.md#operations-and-history)): the objects the filter selects at the time of the branch, written to a file and handed to one person. Only those objects are editable in it; objects outside are read-only context. It merges back like any branch; the merge refuses an operation that touches an object outside the section and reports it. While the subproject is out, the section is marked as held by it (locked by, [E-01-143](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md)) and the host rejects edits to its objects from the main project, unless the project administrator releases it. Built on the branches of a project folder (`openecraft_core::collab::held`): the branch stays in the folder instead of a file, and who may edit the project data may release the section.

## Mark-up and review

People who do not edit the project, on the shop floor, at the customer or on site, mark up the drawings of the
latest project rather than a printout:

- **On the server.** A team server, or the project server today, serves a viewer of the latest state of each project
  in the browser, on a computer, a tablet or a phone. It shows pages, the 3D view and reports, and every change is
  visible as soon as it is made.
- **Mark-ups** are comments, redlines, text, highlights, stamps and photos, placed on a page, on an object or in 3D.
  They are objects of their own on a review layer: they are saved as operations, with their author and time, but
  never change the engineering data.
- **Tied to objects.** A mark-up on a device or a wire stays with it when the page is rearranged, and shows the
  revision it was made on.
- **Worked off in the editor:** engineers see the mark-ups live, answer them, accept them as a change, or reject
  them; the state of each one is kept and listed in the review overview.
- **Rights:** viewers can be given the right to mark up only, per project, without the right to edit.
- **Offline:** a tablet can take a project with it and make mark-ups without a connection; they are sent when it is
  back online.
