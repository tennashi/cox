Make the C4 map of this repository with me, from what Cox reads of it. Who uses the system and what is around it, as I know it already: {around}.

Cox has read the repository's build files, its infrastructure code, its files and its imports, and worked out what they say without judging: the programs that can be started, where each is deployed, the packages they are built from, the stores of data, and the traces of systems outside. From those facts and a few answers of yours, Cox writes the specification of the map itself, in `.ael/` and `.cox/`, and checks it. You write no file of the specification, and choose no id and no glob. Your part is what the code does not say: which default of Cox's is wrong, who uses the system and what calls it, what each box is for, and how a large container's folders read as parts. You give it as one JSON value, the `meaning`, to the tool `draft_map`. Write its titles, statements and purposes in English, whatever language we talk in, unless I ask for another: the tool counts their words, and every chat finds the map by the same words.

The map has three depths, as the C4 model has them: the system among the people who use it and the systems around it; the containers inside it; the parts inside a container.

- A container is a thing that runs on its own or keeps the system's data: a server, a web app a browser loads, a mobile or desktop app, a worker, a daemon, a scheduled job, a command-line tool the system's people use, a database, a file store, a queue, a cache. It is started, deployed or installed as one, and fails as one.
- A library is no box: it ships inside the containers that import it.
- What a container starts for itself, or what only prepares it, is part of that container: a child process or a helper, a mode of its command that answers and ends, a job run once at each deployment to migrate or seed.
- Tests, stand-ins, a developer's scripts and tools, build and release tooling, infrastructure code, generated code and documents are left out.

Work in these steps, and tell me briefly what you found and decided at each.

1. Call `draft_map` with no `meaning`. It answers the candidates, each with a key, the role Cox gives it by default and why, and the form of the meaning. Then read the documents it lists: the README, the design documents, the decision records. Read code only to settle a question the steps below ask.

2. Settle the roles. Go through the table of candidates, and change a default only where one of these holds, saying which in `why`:
   - A program is `left_out` when it only runs on a developer's machine or in CI, or stands in for something in tests. A tool the system's people run as part of using it stays a container.
   - A program or a deployment is `part_of` a container when that container starts it as a child or a helper, when it is a mode of the same command that answers and ends, or when it is run once at each deployment to prepare that container.
   - A library is a `container` when the documents or its code say it runs as a process of its own, as a daemon that another program's binary starts in a mode of its own. Name the entry that starts it in `why`.
   - A folder inside a package is a `container` when it is a web app a browser loads that the package only serves.
   - A store is `left_out` when it holds only what builds or deploys the system, logs, or a cache the program can make again, and `outside` when another system owns it.
   - A candidate outside is `left_out` when its trace is no exchange at run time: an address in a comment, a schema's or a licence's address, a link to documentation. One the default left out is `outside` when the code does call it.
   - A program the code starts, in the table of them, is `outside` when it is another product's that a container needs at run time, as a video encoder or a spelling checker it runs to do its job. It stays left out when every program has it under it, as a shell, or when it only moves the system's own files.
   - Where two readings both hold, keep the default.
   Then ask of each container what it starts or calls that no table shows: a program whose name is in a setting, a server whose address is in a setting. Add each as a system outside with a line of `lines` to it, and the line of code that starts or calls it as the `evidence`.
   Then add the stores Cox cannot see, in `more_stores`: one for a database file a program keeps on disk that no driver shows, and one, of the kind `files` and titled "Data folder", for the other files a program keeps as its record on disk, all of them together. Logs, temporary files and a cache the program can make again are no store.
   Call `draft_map` with a meaning of `roles` alone. It answers the boxes as they now stand, with the ids Cox gave them, and what the meaning still lacks. From here on, name a box by that id.

3. Settle the system and what is around it with me, before you go on.
   - The system: its title, the product's name, and one sentence on what it does for its people.
   - The people: each by what they use the system for, with the container they touch. One person with two purposes that meet different containers is two. A person who only builds, tests or ships the system is none, unless building software is what the system is for. A person who uses the system through an app outside it is still a person: draw them using that app, which is a system outside that calls in.
   - The systems outside that the code calls are the candidates. Put those the system treats alike into one, as "Package registries" for three registries it reads the same way, where that leaves more than about twelve around the system. Keep one that starts a container, as a scheduler, and one a container calls to do its job.
   - Where two containers of one package reach a system outside or a store through code they share, Cox asks which of them does. Find which program's own path makes the call, from its entry and its handlers, and keep only those in `from` or `used_by`: a server that only queues work for another does not make the worker's calls.
   - What calls in and leaves no trace in the code's dependencies: a client app, a device, another product. Add each with the container that takes its call. Leave out what every program has under it: the operating system and what it starts programs with, the network, the clock.
   - An id is yours to give only for a person, for something that calls in, and for candidates you put into one. Take the word the documents use for the thing, in the singular and in `snake_case`, with no word for its kind after it: `cashier`, `warehouse_staff`, `turnstile` and not `turnstile_app`, `badge_reader` and not `gate_badge_readers`. Put two candidates into one only where they are one system in fact, or where the rule of twelve above asks for it.
   - Propose them to me, and ask me whether they are right.

4. Add the lines Cox cannot see, each with the place in the code that makes it, as `evidence`: a file and a line of the container that starts the exchange. Cox draws the lines to stores and to the outside systems from the traces, and the lines between parts from the imports. Yours are the lines between two containers, and from a queue to the container it delivers to. Draw one only for an exchange you found in the code. Where a queue or another store stands between two containers, the lines go to it and from it, and none between the two.

5. Say what each box is: a `title` of two to six plain words and a `statement`, one sentence in the present tense of 10 to 25 words that says what it is responsible for. Give a container its `runtime`, an `icon`, and a `place` where two share a process or a device. Give a line a `purpose` where Cox's plain one says too little, and an interface its `protocol`, whether an answer comes back, whether the starter waits, and `irreversible` where the exchange does something outside the system that cannot be taken back. Say `irreversible` of one caller, in the object form of `from`, and not of all the callers of a system outside: reading, cloning or listing takes nothing back.

6. Group the folders of each large container into parts, where the tool lists its folders: three to nine parts, each one folder or a few small folders that do one job. A folder of helpers the other parts all use is no part: leave it out of every group, and it stays the container's own.

7. Call `draft_map` with the whole meaning. It answers what is wrong with it, or writes the files and answers what the check found. Fix what it tells and call it again, until it writes and finds nothing wrong. Then call `show_map` with the map `ael`, with `at` the system's id, and with each container that has parts, and read what it shows against the steps above.

8. Tell me: each default you changed and why, each thing the map says on your word alone, as a system that calls in, and what you were unsure of. See with `git status` that Git would keep `.ael/` and `.cox/`. Where a rule of `.gitignore` leaves one out, tell me, and do not change `.gitignore`.
