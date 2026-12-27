// Sends the requests of an idempotent-retry contract to your server, in each scenario the contract
// has and in each way it is to be run, and writes what it observed as a JSON Lines history for each
// run, `<out>/<contract>/<run>.jsonl`. `cox --check <contract> --history <out>/<contract>/*.jsonl`
// judges them: a test here fails only when its run could not be made or read, never because the
// server broke the contract.
//
// It plays the client, which sends, gives up and sends again, the people who ask, and the network,
// which loses, delays and doubles. It does not play your real client: what the contract says of
// that rests on the code it names.
//
// Cox wrote this file, with the runs of the contract in CONTRACT. When the contract changes, have
// Cox write it again.

import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const CONTRACT = /* cox:contract */ null;

interface Contract {
  contract: string;
  timeoutMs: number;
  /** What is counted, by id. */
  counts: string[];
  runs: Run[];
}

interface Run {
  id: string;
  title: string;
  cause: string;
  sends: Send[];
}

interface Send {
  intent: number;
  from: number;
  /** When it is sent, if not as soon as the client gave up the one before. */
  at?: number;
  meets:
    | "nothing"
    | "request_lost"
    | "answer_lost_closed"
    | "answer_lost_silent"
    | "request_late"
    | "request_twice";
}

/** `ran`: the server did the work. `kept`: it gave an earlier answer again, and did no work. */
export type How = "ran" | "kept";

export interface Sending {
  /**
   * The client's connection, for the server to see: it aborts when the client goes away. Give it to
   * the server, as the signal of the request: a server that is not given it sees no client gone, and
   * `answer_lost_closed` would be recorded as what did not happen. When it is aborted from the
   * start, the request is lost, and the server must not handle it: if yours does not look before it
   * does the work, begin `send` with `signal.throwIfAborted()` too.
   */
  signal: AbortSignal;
  /**
   * Call it once for each request the server handles, from inside the server: right after the
   * commit, or where it finds the answer it kept, and before it writes the answer.
   */
  handled(how: How): void;
  /**
   * Which wish of a person the request is of, from 1. All of them ask for the same thing. When your
   * client makes a key for each, make the key of this: one intent has one key, however often it is
   * sent.
   */
  intent: number;
  /** Which terminal sends it, from 1. Send each from a client, or a session, of its own. */
  from: number;
}

export interface Answer {
  /** Whether it is the success the contract is about. */
  ok: boolean;
  /** The answer as a reader is to see it, as `201 requestNo 1`. */
  says: string;
}

/** A server nothing was sent to yet. */
export interface World {
  /** Sends the request, with the same body each time, and answers what the server answered. */
  send(sending: Sending): Promise<Answer>;
  /**
   * How many of each thing the contract counts were made so far, for all intents together, read back
   * from where they end up: one that is gone since, as a job already printed, still counts. Those
   * from before the first request are taken off. If one comes after the answer, wait for it here.
   */
  counts(): Record<string, number> | Promise<Record<string, number>>;
}

export interface Setup {
  /** The `test` of bun:test, vitest or node:test. */
  test(name: string, body: () => Promise<void>): unknown;
  /** The folder the histories go to, each contract's in a folder of its name. */
  out: string;
  /** Sets the clock the server reads, in ms from the start of a run, which is 0. */
  now(ms: number): void | Promise<void>;
  /** Makes the world of one run, with the clock at 0. */
  world(): World | Promise<World>;
}

/** When, after a request was sent, what becomes of it happens. */
const AFTER = { copied: 1, overtaken: 1, handled: 3, again: 4, lost: 5, answered: 6 };

const TOOL = "Cox's test helper for idempotent-retry";

/** Takes away the histories a helper wrote in `folder`: of a run that is made no more, or that cannot be made this time, none must be left to be judged. */
function clear(folder: string): void {
  mkdirSync(folder, { recursive: true });
  for (const name of readdirSync(folder).filter((name) => name.endsWith(".jsonl"))) {
    const file = join(folder, name);
    if (readFileSync(file, "utf8").split("\n", 1)[0].includes(JSON.stringify(TOOL))) {
      rmSync(file);
    }
  }
}

/** Makes one test for each run. Call it once, at the top of a test file. */
export function run(setup: Setup): void {
  const contract = CONTRACT as Contract | null;
  if (contract === null) {
    throw new Error("No contract is filled in: have Cox write this file, with --test-helper.");
  }
  const folder = join(setup.out, contract.contract);
  clear(folder);
  for (const { id, title, cause, sends } of contract.runs) {
    const file = join(folder, `${id}.jsonl`);
    setup.test(`${contract.contract}-${id}`, async () => {
      rmSync(file, { force: true });
      const events = await play(contract, sends, setup);
      const head = {
        title,
        run_of: contract.contract,
        about: {
          source: "fault_injection",
          cause,
          tool: TOOL,
        },
        time: { unit: "ms" },
      };
      writeFileSync(file, [head, ...events].map((line) => `${JSON.stringify(line)}\n`).join(""));
    });
  }
}

/** Plays `sends` against a world of their own, and answers what happened, as a history's lines. */
async function play(contract: Contract, sends: Send[], setup: Setup): Promise<object[]> {
  const events: object[] = [];
  let ms = 0;
  const at = async (to: number) => {
    ms = to;
    await setup.now(ms);
  };
  const tell = (event: string, more: object) => events.push({ at: ms, event, ...more });

  await at(0);
  if (sends.some((send) => send.meets === "answer_lost_closed")) {
    // An adapter that keeps the signal to itself would pass here with no client ever gone.
    await lose(await setup.world());
  }
  const world = await setup.world();
  const before = await read(world, contract.counts);
  let last = before;
  const counts = async () => {
    const now = await read(world, contract.counts);
    if (Object.entries(now).some(([id, count]) => count < (last[id] ?? 0))) {
      throw new Error(
        `counts() went down, from ${JSON.stringify(last)} to ${JSON.stringify(now)}: count what was made, gone since or not.`,
      );
    }
    last = now;
    return Object.fromEntries(
      Object.entries(now).map(([id, count]) => [id, count - (before[id] ?? 0)]),
    );
  };

  /** The server handles request `n`; `taken` is whether anybody is there for its answer. */
  const handle = async (n: number, client: "stays" | "leaves", taken: boolean) => {
    const { hows, answer } = await give(world, client, sends[n - 1] as Send);
    if (answer && !answer.ok) {
      throw new Error(`The server did not answer with a success: ${answer.says}`);
    }
    const [how] = hows;
    if (hows.length !== 1 || (how !== "ran" && how !== "kept")) {
      throw new Error(
        `send() calls handled() once for a request, with "ran" after the commit or "kept" where the kept answer is found: it called it with ${JSON.stringify(hows)}`,
      );
    }
    const says = taken && answer ? { answer: answer.says } : {};
    tell("handled", { n, how, counts: await counts(), ...says });
  };

  /** The request sent before, which is still on its way. */
  let late: number | null = null;
  for (const [index, send] of sends.entries()) {
    const n = index + 1;
    if (send.at !== undefined) await at(send.at);
    const sentAt = ms;
    const { intent, from } = send;
    tell("sent", { n, ...(intent > 1 ? { intent } : {}), ...(from > 1 ? { from } : {}) });
    if (late !== null) {
      await at(sentAt + AFTER.overtaken);
      await handle(late, "stays", false);
      late = null;
    }
    switch (send.meets) {
      case "request_lost":
        await at(sentAt + AFTER.handled);
        await lose(world, send);
        tell("request_lost", { n });
        break;
      case "request_late":
        late = n;
        break;
      case "answer_lost_closed":
      case "answer_lost_silent": {
        const closed = send.meets === "answer_lost_closed";
        await at(sentAt + AFTER.handled);
        await handle(n, closed ? "leaves" : "stays", true);
        await at(sentAt + AFTER.lost);
        tell("answer_lost", { n, how: closed ? "closed" : "silent" });
        break;
      }
      case "request_twice":
        await at(sentAt + AFTER.copied);
        tell("request_doubled", { n });
        await at(sentAt + AFTER.handled);
        await handle(n, "stays", true);
        await at(sentAt + AFTER.again);
        await handle(n, "stays", false);
        await at(sentAt + AFTER.answered);
        tell("answered", { n });
        continue;
      case "nothing":
        await at(sentAt + AFTER.handled);
        await handle(n, "stays", true);
        await at(sentAt + AFTER.answered);
        tell("answered", { n });
        continue;
    }
    // Somebody else may ask while this client still waits.
    const next = sends[index + 1]?.at;
    if (next !== undefined && next < sentAt + contract.timeoutMs) continue;
    await at(sentAt + contract.timeoutMs);
    tell("gave_up", { n });
  }
  await at(ms + 1);
  tell("counted", { counts: await counts() });
  return events;
}

/** Whose request it is, and from which terminal. */
type Whose = Pick<Send, "intent" | "from">;

/** Sends a request whose client is gone already, which the server must not handle. */
async function lose(world: World, as: Whose = { intent: 1, from: 1 }): Promise<void> {
  const { hows, answer } = await give(world, "left", as);
  if (hows.length > 0 || answer?.ok) {
    throw new Error(
      "The server handled a request whose signal was aborted from the start: give it the signal, and if it does not look before it does the work, begin send() with signal.throwIfAborted() too.",
    );
  }
}

/**
 * Gives the server one request of a client that `stays` for the answer, `leaves` as soon as the
 * request was handled, or had `left` before the server read it.
 */
async function give(
  world: World,
  client: "stays" | "leaves" | "left",
  { intent, from }: Whose,
): Promise<{ hows: How[]; answer: Answer | null }> {
  const gone = new AbortController();
  const hows: How[] = [];
  if (client === "left") gone.abort();
  try {
    const answer = await world.send({
      signal: gone.signal,
      handled(how) {
        hows.push(how);
        if (client === "leaves") gone.abort();
      },
      intent,
      from,
    });
    return { hows, answer };
  } catch (error) {
    // An HTTP client rejects once its signal aborts.
    if (!gone.signal.aborted) throw error;
    return { hows, answer: null };
  }
}

async function read(world: World, ids: string[]): Promise<Record<string, number>> {
  const counts = { ...(await world.counts()) };
  const said = Object.keys(counts);
  if (said.length !== ids.length || !ids.every((id) => Number.isInteger(counts[id]))) {
    throw new Error(
      `counts() answers a whole number for each thing the contract counts, ${ids.join(" and ")}, and for nothing else, not ${JSON.stringify(counts)}`,
    );
  }
  return counts;
}
