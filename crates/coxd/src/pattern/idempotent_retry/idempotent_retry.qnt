// One request of one client, sent again until it is answered, and a server that keeps its answer.
//
// Cox runs this module with the numbers of a contract, for each fault the contract lists, and reads
// each run back from `event`, `clock` and `runs` alone. Times are in milliseconds.
module idempotent_retry {
  // How long the client waits for an answer, and how long the server keeps one.
  const GIVES_UP: int
  const KEEPS: int
  // Which kept answer the server gives again: "any", "undelivered" or "never".
  const REPLAYS: str
  // How many times the client sends again, at most.
  const RESENDS: int
  // The faults that may happen, by the names a contract lists them by.
  const FAULTS: Set[str]
  // The faults a run is looked for with: a run that breaks `ranOnce` had one of them, and one that
  // breaks `noneSeen` had this many.
  const SEEKS: Set[str]
  const SEEN: int

  type View = Idle | Waits | CannotTell | Answered
  // A request, or an answer, of the send `n`. `copy` tells the request the network copied from its
  // copy.
  type Message = { answer: bool, n: int, copy: bool }
  // The answer the server keeps: when it did the work, and whether it took the answer for
  // delivered.
  type Kept = Nothing | Answer({ at: int, delivered: bool })
  // What happened, as a run of the pattern says it.
  type Event =
    | Start
    | Sent(int)
    | RequestLost(int)
    | RequestDoubled(int)
    | Handled({ n: int, ran: bool })
    | AnswerLost({ n: int, silent: bool })
    | AnswerRead(int)
    | GaveUp(int)

  var event: Event
  var clock: int
  // How many times the server did the work.
  var runs: int
  var kept: Kept
  var client: { view: View, sent: int, until: int }
  var network: Set[Message]
  // The sends the server handled, whose answer is written once.
  var handled: Set[int]
  // The faults that happened.
  var met: Set[str]

  pure def later(a: int, b: int): int = if (a > b) a else b

  // When the server no longer keeps the answer: later than KEEPS after it did the work.
  pure def forgets(k: Kept): int = match k {
    | Nothing => 0
    | Answer(a) => a.at + KEEPS + 1
  }
  pure def forgotten(k: Kept, now: int): bool = k != Nothing and now >= forgets(k)
  pure def replays(k: Kept, now: int): bool = match k {
    | Nothing => false
    | Answer(a) =>
        now < forgets(k) and (REPLAYS == "any" or (REPLAYS == "undelivered" and not(a.delivered)))
  }
  pure def asDelivered(k: Kept): Kept = match k {
    | Nothing => Nothing
    | Answer(a) => Answer({ ...a, delivered: true })
  }

  action init = all {
    event' = Start,
    clock' = 0,
    runs' = 0,
    kept' = Nothing,
    client' = { view: Idle, sent: 0, until: 0 },
    network' = Set(),
    handled' = Set(),
    met' = Set(),
  }

  action sends(now: int): bool = {
    val n = client.sent + 1
    all {
      event' = Sent(n),
      clock' = now,
      client' = { view: Waits, sent: n, until: now + GIVES_UP },
      network' = network.union(Set({ answer: false, n: n, copy: false })),
      runs' = runs, kept' = kept, handled' = handled, met' = met,
    }
  }
  action send = all { client.view == Idle, sends(clock) }
  action resend = all { client.view == CannotTell, client.sent <= RESENDS, sends(clock) }
  // The client holds its resend back until the answer is forgotten.
  action resendLate = all {
    "resend_late".in(FAULTS),
    client.view == CannotTell,
    client.sent <= RESENDS,
    kept != Nothing,
    sends(later(clock, forgets(kept))),
  }

  // The client gives up once nothing of its send is on the way, or, with a request that may come
  // late, while the request is, which then stays on the way. Giving up never takes a message away
  // in silence: an answer that is only slow is an answer lost.
  action giveUp = {
    val ofThis = network.filter(m => m.n == client.sent)
    all {
      client.view == Waits,
      ofThis == Set() or ("request_late".in(FAULTS) and ofThis.forall(m => not(m.answer))),
      event' = GaveUp(client.sent),
      clock' = later(clock, client.until),
      client' = { ...client, view: CannotTell },
      network' = network, runs' = runs, kept' = kept, handled' = handled, met' = met,
    }
  }

  action handle = {
    nondet m = network.filter(m => not(m.answer)).oneOf()
    val now = clock + 1
    val late = forgotten(kept, now)
    val ran = not(replays(kept, now))
    val waited = m.n == client.sent and client.view == Waits
    val givenUp = m.n < client.sent or client.view == CannotTell
    all {
      not(late) or "resend_late".in(FAULTS),
      event' = Handled({ n: m.n, ran: ran }),
      clock' = now,
      runs' = if (ran) runs + 1 else runs,
      kept' = if (ran) Answer({ at: now, delivered: false }) else kept,
      network' = network.exclude(Set(m)).union(
        if (waited and not(m.n.in(handled))) Set({ answer: true, n: m.n, copy: false }) else Set()
      ),
      handled' = handled.union(Set(m.n)),
      met' = met.union(if (late) Set("resend_late") else Set())
                .union(if (givenUp) Set("request_late") else Set()),
      client' = client,
    }
  }

  action readAnswer = {
    nondet m = network.filter(m => m.answer).oneOf()
    all {
      event' = AnswerRead(m.n),
      clock' = clock + 1,
      client' = { ...client, view: Answered },
      kept' = asDelivered(kept),
      network' = network.exclude(Set(m)),
      runs' = runs, handled' = handled, met' = met,
    }
  }

  action requestLost = {
    nondet m = network.filter(m => not(m.answer)).oneOf()
    all {
      "request_lost".in(FAULTS),
      event' = RequestLost(m.n),
      clock' = clock + 1,
      network' = network.exclude(Set(m)),
      met' = met.union(Set("request_lost")),
      client' = client, runs' = runs, kept' = kept, handled' = handled,
    }
  }
  action requestDoubled = {
    nondet m = network.filter(m => not(m.answer) and not(m.copy)).oneOf()
    all {
      "request_twice".in(FAULTS),
      not("request_twice".in(met)),
      event' = RequestDoubled(m.n),
      clock' = clock + 1,
      network' = network.union(Set({ ...m, copy: true })),
      met' = met.union(Set("request_twice")),
      client' = client, runs' = runs, kept' = kept, handled' = handled,
    }
  }
  action answerLost(fault: str, silent: bool): bool = {
    nondet m = network.filter(m => m.answer).oneOf()
    all {
      fault.in(FAULTS),
      event' = AnswerLost({ n: m.n, silent: silent }),
      clock' = clock + 1,
      network' = network.exclude(Set(m)),
      // On a connection that looks open, the server takes the answer for delivered.
      kept' = if (silent) asDelivered(kept) else kept,
      met' = met.union(Set(fault)),
      client' = client, runs' = runs, handled' = handled,
    }
  }

  action step = any {
    send,
    resend,
    resendLate,
    giveUp,
    handle,
    readAnswer,
    requestLost,
    requestDoubled,
    answerLost("answer_lost_closed", false),
    answerLost("answer_lost_silent", true),
  }

  // What the contract says of the server: broken by a run in which one of SEEKS happened.
  val ranOnce = runs <= 1 or met.intersect(SEEKS) == Set()
  // Broken by a run worth showing when no run breaks `ranOnce`.
  val noneSeen = not(
    client.view == Answered and network == Set() and met.intersect(SEEKS).size() >= SEEN
  )
}
