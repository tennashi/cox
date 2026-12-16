// Sends the request of an idempotent-retry contract to your server, with one fault at a time, and
// writes what it observed as a JSON Lines history for each run. `cox --check <name> --history
// <out>/<name>.jsonl` judges them: a test here fails only when its run could not be made or read,
// never because the server broke the contract.
//
// It plays the client, which sends, gives up and sends again, and the network, which loses, delays
// and doubles. It does not play your real client: that yours gives up when the contract says, sends
// the same request again, and one at a time, stays an assumption.
//
// Cox wrote this file, with the numbers of the contract in CONTRACT. When the contract changes,
// have Cox write it again.

import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const CONTRACT = /* cox:contract */ null;

interface Contract {
  contract: string;
  givesUpMs: number;
  keepsMs: number;
  effects: { id: string }[];
  faults: Fault[];
}

export type Fault =
  | "request_lost"
  | "answer_lost_closed"
  | "answer_lost_silent"
  | "request_late"
  | "request_twice"
  | "resend_late";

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
}

export interface Answer {
  /** Whether it is the success the contract is about. */
  ok: boolean;
  /** The answer as a reader is to see it, as `201 requestNo 1`. */
  says: string;
}

/** A server nothing was sent to yet. */
export interface World {
  /** Sends the request, the same one each time, and answers what the server answered. */
  send(sending: Sending): Promise<Answer>;
  /**
   * How many of each effect of the contract were made so far, read back from where they end up:
   * one that is gone since, as a job already printed, still counts. Those from before the first
   * request are taken off. If an effect comes after the answer, wait for it here.
   */
  counts(): Record<string, number> | Promise<Record<string, number>>;
}

export interface Setup {
  /** The `test` of bun:test, vitest or node:test. */
  test(name: string, body: () => Promise<void>): unknown;
  /** The folder the histories go to. */
  out: string;
  /** Sets the clock the server reads, in ms from the start of a run, which is 0. */
  now(ms: number): void | Promise<void>;
  /** Makes the world of one run, with the clock at 0. */
  world(): World | Promise<World>;
  /** Faults the contract does not list, to record what the server does. Cox judges no such run. */
  also?: readonly Fault[];
}

type AnswerLost = "answer_lost_closed" | "answer_lost_silent";

interface Send {
  /** When it is sent, if not as soon as the client gave up the one before. */
  at?: number;
  meets: Exclude<Fault, "resend_late"> | "nothing";
}

interface Scenario {
  id: string;
  title: string;
  cause: string;
  sends: Send[];
}

/** When, after a request was sent, what becomes of it happens. */
const AFTER = { copied: 1, overtaken: 1, handled: 3, again: 4, lost: 5, answered: 6 };

/** How far past `keepsMs` a late resend is sent. */
const LATE_BY = 1_000;

/** Makes one test for each run. Call it once, at the top of a test file. */
export function run(setup: Setup): void {
  const contract = CONTRACT as Contract | null;
  if (contract === null) {
    throw new Error("No contract is filled in: have Cox write this file, with --test-helper.");
  }
  for (const scenario of scenarios(contract, setup.also ?? [])) {
    const name = `${contract.contract}-${scenario.id}`;
    const file = join(setup.out, `${name}.jsonl`);
    setup.test(name, async () => {
      // A run that cannot be made must not leave an earlier one to be judged.
      rmSync(file, { force: true });
      const events = await play(contract, scenario.sends, setup);
      const head = {
        title: scenario.title,
        run_of: contract.contract,
        about: {
          source: "fault_injection",
          cause: scenario.cause,
          tool: "Cox's test helper for idempotent-retry",
        },
        time: { unit: "ms" },
      };
      mkdirSync(setup.out, { recursive: true });
      writeFileSync(file, [head, ...events].map((line) => `${JSON.stringify(line)}\n`).join(""));
    });
  }
}

function scenarios(contract: Contract, also: readonly Fault[]): Scenario[] {
  const { givesUpMs, keepsMs, faults } = contract;
  const lost = (["answer_lost_closed", "answer_lost_silent"] as const).find((f) =>
    faults.includes(f),
  );
  const all: Scenario[] = [
    {
      id: "answered",
      title: "Nothing is lost, and the client reads the answer",
      cause: "Nothing is injected.",
      sends: [{ meets: "nothing" }],
    },
    ...[...new Set([...faults, ...also])].map((fault) => ({
      id: fault.replaceAll("_", "-"),
      ...FAULTS[fault](keepsMs, lost ?? "answer_lost_closed"),
    })),
  ];
  // A third send that comes later than the answer is kept would be another fault.
  if (lost && 2 * givesUpMs <= keepsMs) {
    all.push({
      id: "answer-lost-twice",
      title: "The answer is lost, and the answer to the resend too",
      cause: `The first two times: ${LOSES[lost]}`,
      sends: [{ meets: lost }, { meets: lost }, { meets: "nothing" }],
    });
  }
  return all;
}

const LOSES: Record<AnswerLost, string> = {
  answer_lost_closed:
    "The request's signal aborts once the server handled it, before it writes the answer.",
  answer_lost_silent: "The answer is thrown away, and the request's signal never aborts.",
};

const FAULTS: Record<Fault, (keepsMs: number, lost: AnswerLost) => Omit<Scenario, "id">> = {
  request_lost: () => ({
    title: "The request is lost, and the client sends it again",
    cause: "The request's signal is aborted before the server reads it.",
    sends: [{ meets: "request_lost" }, { meets: "nothing" }],
  }),
  answer_lost_closed: () => ({
    title: "The answer is lost, the server sees the client gone, and the client sends again",
    cause: LOSES.answer_lost_closed,
    sends: [{ meets: "answer_lost_closed" }, { meets: "nothing" }],
  }),
  answer_lost_silent: () => ({
    title: "The answer is lost, the server does not see it, and the client sends again",
    cause: LOSES.answer_lost_silent,
    sends: [{ meets: "answer_lost_silent" }, { meets: "nothing" }],
  }),
  request_late: () => ({
    title: "The request reaches the server only after the client gave it up and sent again",
    cause:
      "The first request is given to the server after the client gave up, just before the resend, and its signal never aborts.",
    sends: [{ meets: "request_late" }, { meets: "nothing" }],
  }),
  request_twice: () => ({
    title: "The network delivers the request twice",
    cause: "The request is given to the server twice, the second once the first was handled.",
    sends: [{ meets: "request_twice" }],
  }),
  resend_late: (keepsMs, lost) => ({
    title: "The answer is lost, and the client sends again when it is no longer kept",
    cause: `${LOSES[lost]} The resend is held back until ${keepsMs + LATE_BY} ms.`,
    sends: [{ meets: lost }, { at: keepsMs + LATE_BY, meets: "nothing" }],
  }),
};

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
  const effects = contract.effects.map((effect) => effect.id);
  const before = await read(world, effects);
  let last = before;
  const counts = async () => {
    const now = await read(world, effects);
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
    const { hows, answer } = await give(world, client);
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
    tell("sent", { n });
    if (late !== null) {
      await at(sentAt + AFTER.overtaken);
      await handle(late, "stays", false);
      late = null;
    }
    switch (send.meets) {
      case "request_lost":
        await at(sentAt + AFTER.handled);
        await lose(world);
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
    await at(sentAt + contract.givesUpMs);
    tell("gave_up", { n });
  }
  await at(ms + 1);
  tell("counted", { counts: await counts() });
  return events;
}

/** Sends a request whose client is gone already, which the server must not handle. */
async function lose(world: World): Promise<void> {
  const { hows, answer } = await give(world, "left");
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
    });
    return { hows, answer };
  } catch (error) {
    // An HTTP client rejects once its signal aborts.
    if (!gone.signal.aborted) throw error;
    return { hows, answer: null };
  }
}

async function read(world: World, effects: string[]): Promise<Record<string, number>> {
  const counts = { ...(await world.counts()) };
  const said = Object.keys(counts);
  if (said.length !== effects.length || !effects.every((id) => Number.isInteger(counts[id]))) {
    throw new Error(
      `counts() answers a whole number for each effect of the contract, ${effects.join(" and ")}, and for nothing else, not ${JSON.stringify(counts)}`,
    );
  }
  return counts;
}
