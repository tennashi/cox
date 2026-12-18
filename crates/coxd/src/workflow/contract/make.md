Make a contract of this project with me. Its name: {name}. What it is to promise: {about}.

A contract says what must stay true of the things the project keeps, whatever is asked of them, in what order, and whatever fails on the way. It is not a list of endpoints with their answers. It is told from the objects, the records and states the project keeps, and from the parties that act on them. You write a small model of how those objects change, say which properties must hold of it, and tie each part of the model to the code that stands for it. Cox checks the model with Quint, follows the code as it changes, and shows the model beside the code on the stage. The form of a contract is at the end of this message.

Work in these steps, and tell me briefly what you found and decided at each. Ask me before you settle what only I can know: what is promised, to whom, and what may never happen.

1. Survey before you write anything.
   - Call `show_map` and read what it answers: the boxes the promise goes through, the drivers that start it, the places it runs in, and each state with who writes it. A project with no map can still have a contract; tell me so, and read the code instead.
   - Read the code the promise is kept by: the types that hold the state, every place that writes it, the checks made before a write, and the tests there are of it.
   - Read the contracts the project has already, in `contracts/` of the project's folder and of each repository, so that this one says nothing a second time, and is written the way they are.
   - Then settle two things with me. First, where we start from: from the code there is, whose promise we draw out of it, or from the model, before there is code. Second, where the contract goes: `contracts/<name>/` in the project's folder, for a promise that several repositories keep together, or in a repository's folder, to keep it with that repository's code. Settle the name with me too if I gave none: short, in lower case with `-`, after what is promised.

2. Settle what is promised with me, before you write the model.
   - Start from the objects, not from the endpoints: the records that are kept, the states each can be in, and what makes one, changes one or removes one. Several endpoints, jobs and screens are often operations on one object.
   - Name the parties that act on them, and what each can tell of an object from the answers it got. What a party cannot tell, as after an answer was lost, is where promises break.
   - Propose the properties to me, each in one plain sentence that says what never happens, or what always holds, as "One wish makes no second order". Most contracts have two to five. Ask me whether they are the right ones, and which matters most.
   - Then propose the way to say them, and why:
     - a Quint model of its own, when the promise is about how objects change over several steps, or when the code's words are its own;
     - the pattern `idempotent-retry`, when it is one operation that is sent again when no answer comes;
     - the table of states, views and events, when what matters is the answer to each request in each situation.
     A pattern's contract and a table may have a model of their own too.
   - When we start from the code, say what the code does, and not what it should do. Where the two differ, tell me: that is a finding, not something to smooth over.

3. Write the Quint model, `<model>.qnt` in the contract's folder. Skip this step for a pattern's contract or a table that needs no model of its own.
   - Model the changes of state, and only those: what is kept, and what a party believes of it where a property reads that. Leave out what an operation returns, the HTTP status, logging, and whatever else the code does that no property reads.
   - Give each object a type of records, and a variable that keeps them. Write one action for each operation on an object: what it asks for before it is taken, then what it changes. Use the code's own words for the names where there is code.
   - Write each property as a `val` over the variables.
   - Write a guard that a property rests on as a switch: a constant that `main` gives the value `true`, used as `SWITCH implies X`. The page then shows the clause as `X`, and with the switch `false` the model shows what breaks without the guard.
   - Keep what several contracts say alike in a file beside them, and take it in with `import … from`.
   - Check it as you go: call `check_contract` with the contract's name and `model: true`. Quint refuses a model whose types do not fit. For each property it answers whether a run breaks it. A run that breaks one is either a real hole, which you tell me of, or a model that says too little, which you fix.
   - Do not trust a property that holds because nothing happens. See that the states it is about are reached: turn a switch off, or write a `val` that says the state is never reached, and expect a run that breaks it. A property that no run breaks is not proven; say so.

4. Write `contract.json`, with the model tied to the code.
   - Write the title, the invariants, each with the `val` that says it in `model.properties`, and `paths`, the code whose change makes the evidence stale.
   - Write no line number. Name the code by its text: `has`, a text that is in the file once; `until`, how the line begins that ends what `has` begins; and `in`, the definition of the model a text is in. Copy each text from the file as it is now.
   - Fill in the keys that tell the model by its objects, from the code and not from memory:
     - `pairs`, each with the `object` it is of and a `role` where create, update or remove does not say it; and `links`, each with its `role`, as `precondition`, `result`, `stored` or `unguarded`, the `store` the code goes through, and a `gap_id` where the code has nothing for it, or less than the model asks.
     - `stores`: where the code keeps what the model has as variables.
     - `outside`: what the code does to an object that the model has no action for. Look for these on purpose: go through every writer the Map tells of each state, and search the code for other writes. Another way into an operation is `kind: "entry"`, as a job or an import that does not go through the checks; an operation the model has none of is `kind: "outside"`.
     - `contrasts`: where an operation's guard and a property look at an object differently, as a guard that looks at the last 30 seconds under a property that speaks of the whole day.
     - `unverified`: what no run of the model or of the code tells of a property, as two requests at once.
     - `assumptions`: what the model takes for granted of libraries, the clock, the network and whatever else is around.
   - Number the gaps as you find them, and tell me each one in a sentence. A gap is the contract doing its work: do not hide one to make the page look whole.
   - Call `check_contract` with the contract's name, and fix what it refuses until it refuses nothing: a text that is gone or there twice, a definition the model lacks, an id the Map lacks.
   - Call `show_contract`, and go through the page with me: each object with its operations, each property with what it reads, the gaps, and what needs attention. Change what I do not read the way you meant it.

5. Where there is code, ask me whether to try the contract on it, and how far.
   - Runs: have a test play the operations against the real code, write what happened as a history, and take it in with `check_contract` and `history`. The runs are kept in `runs/`, each with what the check found of it.
   - Mutations: for each guard a property rests on, write a mutation that breaks it, with the tests that should then fail. Break the guard, run the tests, and record the result with `check_contract` and `mutation`. A mutation that survives is a property no test protects; tell me.
   - Say what is left: the properties no run shows, the gaps that are open, and what I am to decide.
