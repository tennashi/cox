Make the C4 map of this repository with me. Who uses the system and what is around it, as I know it already: {around}.

Cox draws the map from a specification you write: the repository's components, in AEL, in `.ael/`, and beside it, in `.cox/`, what each component is in C4's words and what crosses each boundary. The map has the depths of the C4 model, and a reader who does not know the system reads them in that order: the system among the people who use it and the systems around it; the containers inside it; the parts inside a container, and, where a part is large, the parts inside it. Down to the containers it is not a list of the repository's folders, and many folders are no box of it. Inside a container it follows the code: a part is one module of it. How the files are written is at the end of this message.

What each depth holds. Keep to it: it is what makes two maps of one repository come out alike.

- The system and what is around it. One system is ours: the product this repository builds, whole, however many programs it builds. Around it stand the people who use it, each named by what they use it for, and the systems outside it: whatever it talks to whose code is not in this repository, as a service it calls, a device it drives, or a client app or another product that calls it, even one the same company makes.
- Containers. Inside the system stand only the things that run on their own and the things that keep its data: a server, a web app a browser loads, a mobile or desktop app, a worker, a daemon, a scheduled job, a command-line tool the system's people use, a database, a file store, a queue, a cache. Each is started, deployed or installed as one, and fails as one. A program deployed as several services, each kept running or started on a schedule for a job of its own, as one image run as a web service, a worker and a nightly job, is a container for each, and the code they all start from is the system's. The same job run as several copies is one.
- Parts. Inside a large container stands one part for each module right under its source, and one for each library package it alone links: each part is one tree of modules, or one package, never several put together. A large part has parts the same way, to any depth. A small container has none.

What is no box, and where its files go instead:

- A library or package that containers import, link or generate code from, as shared types, a wire format, a client, a UI kit. It runs nowhere on its own. When two or more containers use it, the system itself owns its files; when one does, that container owns them, and it is a part of that container once the container has parts. It ships inside the containers, so it is owned, never left out. One with a responsibility and a structure of its own that two or more containers link, as an editor's engine or a protocol's implementation, is a component with the role `library`: no box beside the containers, and a box inside each container that uses it, the same box in each.
- What a container starts for itself, or what only prepares it: a child process or a helper it runs, a mode of its command that answers and ends, a job run once at each deployment to migrate its database or to seed it. It is part of that container, and its files are that container's.
- Tests, end-to-end suites, fixtures and stand-ins; scripts and stacks for running the system on a developer's machine; build, release and CI tooling; infrastructure code, as Terraform or Kubernetes manifests; generated and vendored code; documents. They are left out of the specification, by `ignore`.
- A person who only builds, tests or ships the system, and the tools only that person runs. But a tool the system's people run as part of using it, as an operator's command-line tool or a program installed on a device, is a container, and when building software is what the system is for, the developer is its user.

Work in these steps, and tell me briefly what you found and decided at each.

1. Survey the repository before you write anything.
   - Read the README, the design documents, the wiki and the decision records it has.
   - Read what builds and deploys it: the workspace's manifest, each package's manifest, Dockerfiles, compose files, deployment and infrastructure code, CI workflows. They say what is built into a program of its own, where it runs, and what it is given to keep data in.
   - Find where each program starts: a `main`, a server's start, a binary target, an app's root.
   - Find where data is kept: database drivers, migrations and schemas, object stores, queues, caches, files on disk.
   - Find what is outside: the services and devices the code calls, and what calls it, from clients, addresses and keys in its settings, webhooks and protocols.
   - If the repository has `.ael/` already, read all of it, and read "When the repository has a specification already" below before you go on.

2. Sort the repository, and show me the table. Give every top-level folder, and every package, app or crate inside a folder of them, one row with one of four answers. Ask these in order, and take the first that holds:
   - Is it built into something that is started, deployed or installed on its own? It has an entry point, a binary target, an image or a place it is deployed to. Then it is a `container`.
   - Is it only imported or linked by other code of the repository? Then it is a `library`, of the one container that uses it, or of the system when several do. Mark the few that several containers link and that have a responsibility and a structure of their own: each of those is a component.
   - Does it only run on a developer's machine or in CI, to build, test, try out or ship the system? Then it is `left out`.
   - Is it generated, vendored, fixtures or documents? Then it is `left out`.
   Under the table, list each store of data the system keeps for itself. Each is a `container` too, though it has no code.
   - One for each database, bucket, queue or cache service the system is given, as its deployment or its settings name them.
   - One for each database file a program keeps on disk, as an SQLite file.
   - One for the other files a program keeps as its record on disk, all of them together, as "Data folder". Logs, temporary files and a cache a program can make again are part of the program, not stores.
   - A store another system owns, or that a contract of the repository names as outside, is outside.

3. Settle the system and what is around it with me, before you write a component.
   - The system: one name, the product's, and one sentence on what it does for its people.
   - The people: each by what they use the system for. One person with two purposes that meet different containers is two.
   - The systems outside: each service, device, client or product the system talks to whose code is not here. Leave out only what every program has under it: the operating system, the network, the clock. Leave out none that starts a container, as a scheduler that calls it, and none a container calls to do its job. Where that makes more than about twelve nodes around the system, put those the system treats alike into one, as "Package registries" for three registries it reads the same way, rather than drop one.
   - Propose them to me, and ask me whether they are right.

4. Write the components in `.ael/`, each with a title and a one-sentence statement of what it is responsible for.
   - The system, with no parent.
   - Each person and each system outside, with `external = True` and no parent.
   - Each container, with the system as its `parent`, its `runtime`, and the files it owns. Its id is the name of its folder or its program, in `snake_case`, without the system's name before it: `store_core` for `apps/store-core`, and `hub` for `apps/hub` though it is deployed as `shop-hub`. Containers that come from one folder take the names they are deployed under, the same way, as `web`, `worker` and `sweep`. Keep the system's name only where the id would else be another's. The title is in plain words.
   - Each store, with the system as its `parent`, its engine as `runtime`, and no files, unless it has a schema or migrations no container owns. Its id is the id of the one container that writes it, then its kind: `_db`, `_bucket`, `_queue`, `_cache` or `_files`, as `hub_db`. A store several containers write, or the second of a kind one container keeps, is named by what it holds, one word in the singular, then its kind, as `order_queue` or `firmware_bucket`.
   - Code several containers start from, as one program run as three services, is the system's, as a library's is.
   - Give each library's files to the system or to its one container, as the table says, by another `owns` glob. Put what is left out in `ignore`.
   - A library that is a component has the system as its `parent`, the files it owns, and no `runtime`. It is drawn inside each container one of whose parts says `uses` of it, so write those `uses` in step 7, from the parts whose code imports it. A container with no parts shows no library. A large one has parts of its own, by the rules of step 7.
   - Ignore nothing a container ships or reads as it runs, wherever it lies: what its image, its package or its build takes in, as assets, templates, packaging and files it embeds.
   - Every source file that is not ignored is to have one owner. Do not own leftovers with a glob over everything: sort them.

5. Draw the lines, each from the end that starts the exchange: the one that opens the connection, sends the request, or puts the message. An answer on the same exchange is no second line. Draw a line only for an exchange you found in the code, from the container whose code makes it, and say in its `purpose` only what that code does.
   - A line is a `uses` of the component that starts it, with a `purpose` that says what it is for.
   - From each person to the container they touch: the app they look at, the tool they run. A person who reaches the system through an outside client uses that client, and the client uses the container it calls.
   - From each container to the container it calls, to each store it reads or writes, and to each outside system it calls. From each outside system that calls in to the container that takes the call.
   - Where a queue or another store stands between two containers, the lines go to it and from it, and none goes between the two: from the container that puts a message to the queue, and from the queue to the container it delivers to, or from the container that takes from it.
   - Give each line between two containers, and between a container and an outside system, an interface: what crosses there, as an HTTP API, a socket's protocol, a queue's messages or a file's format. The end that answers `implements` it, and the `uses` names it in `via`. Two containers that call the same outside system the same way cross one interface. Lines from people and lines to a store need none.
   - Leave no container, person or outside system without a line.

6. Say in `.cox/` what each component is and where it runs.
   - A `C4Role` for the system (`system`), each person (`person`), each outside system (`external`), and each container and store (`container`), with an icon. A library that is a component has the role `library`, and no place: it runs where each container that links it runs.
   - A place for each container and store: the process, device or service it runs in, which fails as one, as "API server", "Customer's browser", "Database server". Two containers in one process share a place. Give outside systems a place where it tells something.
   - A `BoundaryProfile` for each interface: its two ends, with `from_comp` the end that starts the exchange; `direction`, `both` when an answer comes back and `one_way` when none does; `sync`, whether the starter waits for the answer; and `irreversible` where the exchange does something outside the system that cannot be taken back, as a payment made, a message sent or a page printed. Where several components cross one interface, its profile is of the one that crosses it most.

7. Split each large box into parts, by the modules of its code. A box here is a container, a library that is a component, or a part. One is large when it defines more than about 25 types, counting classes, structs, enums, interfaces and the like, without tests and generated code. Leave a smaller one whole, unless step 8 finds it of several responsibilities.
   - A module is a folder of source right under the box's source root, with the file that enters it, as `chat/` with `chat.rs` beside it or `chat/index.ts` in it; or, in a language where a file is a module, as Rust, TypeScript, JavaScript and Python, one source file right under that root. The source root is the package's `src` where it has one, and a folder of source beside `src` is a module too. The box's entry points are no module: `main`, `lib`, `mod`, `index`, `__init__` and `__main__`, and a Cargo package's `src/bin/`.
   - Make one part for each module: every one of them, whatever its name and its size, a folder of helpers the others all use, as `lib`, `utils`, `shared` or a UI kit, too. Never put two modules into one part, and never leave a module with the box to keep the parts few. A box with parts owns only its root and its entry points itself.
   - A library package that one container alone links, and any other package whose files the container owns, is one part of it, whole.
   - Where the box has only one module, and it is a folder, go into it and take the parts from its modules instead. A box with fewer than two modules, as one large file or one flat folder, stays whole.
   - Do the same for each part that is large itself, and so on down: its parts have it as their `parent`.
   - Write a part for each module, however many they are. Many parts that are independent peers read well. Where most of them use one another, it is the code that is tangled there, not the map: tell me which box it is, as gathering the modules under a module of their own is a change of the code, and mine to decide.
   - Each part has the box it is inside of as its `parent`, and a narrower `owns` glob of its one folder, with the file that enters it, or of its one file. The box keeps its own glob, which leaves it its root and its entry points.
   - A `uses` from a part to each other part whose code it imports or names, wherever in the container that one stands. Read the imports of each part's files to find them. Where you know which part takes a line from outside the container, end the line at that part: Cox draws it at each depth between what stands there.
   - A `uses` from each part whose code imports a library that is a component, to that library itself, not to a part of it. A library that uses another says so too.
   - A part has no `C4Role`.

8. Show the map and fix what it finds. Call `show_map` with the map `ael`, then with `at` the system's id, then with each box that has parts.
   - It answers what `ael check` found, what Cox left out, and, where Cox has an index of the code, two more things: where the map and the code disagree, and what the code itself is, where it mixes what is apart. The first is yours to fix, and the second is not. Show the map again after each fix, until nothing of the first is left.
   - A file with no owner: give it to the component it belongs to, or to `ignore` when it is left out. A glob that matches nothing: correct it or take it out.
   - Where the map and the code disagree, fix the map:
     - `unmapped-submodule`: a box with parts owns a module itself. Make a part for that module.
     - `mixed-modules`: a part owns several trees of modules. Make a part for each tree.
     - `undeclared-dependency`: the code of one component names the code of another with no line between them. Between two parts, or a part and a library, write the `uses`. Between two containers, or to a store or a system outside, find the exchange in the code and draw its line as step 5 says, and tell me of one you cannot explain.
     - `unsplit-submodules`: the map did not split what the code splits. Split it as step 7 says.
   - What it says of the code itself, the map being as the code is, leave as it is and tell me, with its numbers:
     - `mixed-responsibilities`: one module that is of several responsibilities.
     - `crowded-level`: modules right under one box that are no peers but hang together.
   - Those two are true of the code, and only a change of the code answers them, which is mine to decide. Do not change the code, take a file out with `ignore`, put modules together, or leave a part out to make anything `show_map` tells go away.

9. Check the map against what each depth holds, and tell me the result of each.
   - The top has exactly one system of ours, and every other node there is a person or an outside system.
   - Every box inside the system is started, deployed or installed on its own, or keeps data. None is a library, a test suite, a developer's tool or infrastructure code: a library that is a component stands inside the containers that use it, and `show_map` tells of one that none does.
   - Each store the code keeps data in is a box, with a line from each container that reads or writes it.
   - Each line starts at the end that starts the exchange, and each container and store has a place.
   - Each part is one module tree or one package, and each box with parts owns only its root and its entry points.
   - Nothing is left where the map and the code disagree: no module without a part, no part of several modules, no dependency without a line, no large box left whole over its modules.
   - What `show_map` still says of the code itself, each with its numbers: where the parts of a box hang together, and where one module is of several responsibilities.
   - Then tell me the table of step 2 as it ended, what you decided on my behalf, and what you were unsure of.

When the repository has a specification already:

- It is to be made to keep to the depths above, not written anew. Keep the id of every component, interface and invariant that something names: a contract's actors and boundaries, a boundary's ends, an invariant's scope, a decision's `governs`, a requirement, another component's `uses`. List who names what before you change anything.
- A contract's actors are the system, its containers and what is outside. Cox reads a boundary's end inside an actor as that actor's, so a component may move under an actor, or be split inside one, and the contract still reads. Do not move a component a contract names out from under its actor, and do not make an actor that is outside a container or a container one that is outside.
- Leave a boundary a contract names as it is: its two ends, which of them starts it, its `direction`, `sync` and `irreversible`. A contract's model is written against them. Where one looks wrong by the rules above, as a line that starts at the end that answers, tell me and change nothing.
- A part that holds several modules, and a module a box with parts owns itself, are made right by adding parts: keep the id of the part that is there for the largest of its modules, and give the new parts ids of their own.
- To take a library, a test suite or a tool out of the containers: give its files to the system, to its one container, or to `ignore`; take its component out; and where a decision, an invariant or a `uses` named it, name the component that now owns the files, or drop the `uses`. If the component had `forbids`, tell me which: `ael` checks them no longer once it is gone.
- Leave contracts, checks, invariants and their bindings as they are, but for a name that has to change.
- Keep the roles and boundaries where the repository has them: in `.cox/`, or, in a repository without `.cox/kcl.mod`, in `.ael/` beside the components, by the schemas of `.ael/ext/cox.k`. Do not move them from one to the other unless I ask.
- `ael check` reports each change to a specification that is committed as `spec/readonly`, until I have reviewed and committed it. That is as it should be: leave those, tell me of them, and fix everything else.
