// What a person wants done, each wish an intent, asked for by requests that are sent again until
// they are answered, and a server that keeps its answers to tell a resend from a new wish.
//
// Cox runs this module with the switches of a contract, for each property and each scenario of it,
// and reads each run back from `event`, `clock` and `counts` alone. Times are in milliseconds.
module idempotent_retry {
  // How long a client waits for an answer, and how long the server looks back for one it kept.
  const TIMEOUT: int
  const WINDOW: int
  // What the server takes for the same request, "body" or "key", and which kept answer it gives
  // again: "any", "undelivered_only" or "never".
  const MATCH_BY: str
  const WHEN: str
  // Whether the server writes all that one request makes at once, or may stop in between.
  const SAME_TX: bool
  // How many times a client sends one intent again, at most.
  const RESENDS: int
  // When a second intent with the same body is asked for: "never", "after" the first was answered,
  // or "elsewhere", from another terminal, once the first was sent.
  const SECOND: str
  // The faults that may happen, and those a run is looked for with: a run worth showing had SEEN
  // of them.
  const FAULTS: Set[str]
  const SEEKS: Set[str]
  const SEEN: int

  type View = Idle | Waits | CannotTell | Answered
  // A request, or an answer, of the send `n` of `intent`. `copy` tells the request the network
  // copied from its copy; `kept` is the answer's place among those the server kept.
  type Message = { answer: bool, n: int, intent: int, copy: bool, kept: int }
  type Kept = { id: int, intent: int, at: int, delivered: bool }
  // What happened, as a run of the pattern says it.
  type Event =
    | Start
    | Sent({ n: int, intent: int })
    | RequestLost(int)
    | RequestDoubled(int)
    | Handled({ n: int, ran: bool })
    | Stopped(int)
    | AnswerLost({ n: int, silent: bool })
    | AnswerRead(int)
    | GaveUp(int)

  pure val INTENTS = if (SECOND == "never") Set(1) else Set(1, 2)

  var event: Event
  var clock: int
  // What the requests of each intent made, and what came of those together.
  var made: int -> int
  var counts: { first: int, rest: int }
  var kept: Set[Kept]
  // Each intent's client: what it can tell, its last send and how many it made of the intent.
  var clients: int -> { view: View, n: int, sends: int, until: int }
  var sent: int
  var network: Set[Message]
  // The sends whose answer is written: a send is answered once.
  var handled: Set[int]
  // The faults that happened.
  var met: Set[str]

  pure def later(a: int, b: int): int = if (a > b) a else b
  pure def isLive(k: Kept, now: int): bool = now <= k.at + WINDOW
  pure def isSame(k: Kept, intent: int): bool = MATCH_BY == "body" or k.intent == intent
  pure def isGivenAgain(k: Kept, intent: int, now: int): bool = and {
    isSame(k, intent),
    isLive(k, now),
    WHEN == "any" or (WHEN == "undelivered_only" and not(k.delivered)),
  }
  // An answer counts as delivered once it is written, until the server sees the client gone.
  pure def told(those: Set[Kept], id: int, delivered: bool): Set[Kept] =
    those.map(k => if (k.id == id) { ...k, delivered: delivered } else k)

  action init = all {
    event' = Start,
    clock' = 0,
    made' = INTENTS.mapBy(_ => 0),
    counts' = { first: 0, rest: 0 },
    kept' = Set(),
    clients' = INTENTS.mapBy(_ => { view: Idle, n: 0, sends: 0, until: 0 }),
    sent' = 0,
    network' = Set(),
    handled' = Set(),
    met' = Set(),
  }

  action serverRests = all { made' = made, counts' = counts, kept' = kept, handled' = handled }

  action sends(intent: int, now: int): bool = {
    val n = sent + 1
    all {
      event' = Sent({ n: n, intent: intent }),
      clock' = now,
      sent' = n,
      clients' = clients.setBy(intent, c =>
        { view: Waits, n: n, sends: c.sends + 1, until: now + TIMEOUT }),
      network' = network.union(Set({ answer: false, n: n, intent: intent, copy: false, kept: 0 })),
      serverRests, met' = met,
    }
  }
  action send = {
    nondet intent = INTENTS.oneOf()
    all {
      clients.get(intent).view == Idle,
      or {
        intent == 1,
        SECOND == "after" and clients.get(1).view == Answered,
        SECOND == "elsewhere" and clients.get(1).view != Idle,
      },
      sends(intent, clock),
    }
  }
  action resend = {
    nondet intent = INTENTS.oneOf()
    val c = clients.get(intent)
    all { c.view == CannotTell, c.sends <= RESENDS, sends(intent, clock) }
  }
  // The person taps again only when the server looks back no more.
  action resendLate = {
    nondet k = kept.oneOf()
    val c = clients.get(k.intent)
    all {
      "resend_late".in(FAULTS),
      c.view == CannotTell,
      c.sends <= RESENDS,
      sends(k.intent, later(clock, k.at + WINDOW + 1)),
    }
  }

  // A client gives up once nothing of its send is on the way, or, with a request that may come
  // late, while the request is, which then stays on the way. Giving up never takes a message away
  // in silence: an answer that is only slow is an answer lost.
  action giveUp = {
    nondet intent = INTENTS.oneOf()
    val c = clients.get(intent)
    val ofThis = network.filter(m => m.n == c.n)
    all {
      c.view == Waits,
      ofThis == Set() or ("request_late".in(FAULTS) and ofThis.forall(m => not(m.answer))),
      event' = GaveUp(c.n),
      clock' = later(clock, c.until),
      clients' = clients.set(intent, { ...c, view: CannotTell }),
      network' = network, sent' = sent, met' = met, serverRests,
    }
  }

  action handle = {
    nondet m = network.filter(m => not(m.answer)).oneOf()
    val now = clock + 1
    val c = clients.get(m.intent)
    val late = kept.exists(k => k.intent == m.intent and not(isLive(k, now)))
    val found = kept.filter(k => isGivenAgain(k, m.intent, now))
    val ran = found == Set()
    // Of several, the newest is given.
    val id = if (ran) kept.size() + 1 else found.fold(0, (last, k) => later(last, k.id))
    val waited = m.n == c.n and c.view == Waits
    val lateRequest = m.n < c.n or c.view == CannotTell
    all {
      not(late) or "resend_late".in(FAULTS),
      event' = Handled({ n: m.n, ran: ran }),
      clock' = now,
      made' = if (ran) made.setBy(m.intent, x => x + 1) else made,
      counts' = if (ran) { first: counts.first + 1, rest: counts.rest + 1 } else counts,
      kept' = if (ran) kept.union(Set({ id: id, intent: m.intent, at: now, delivered: true }))
              else told(kept, id, true),
      network' = network.exclude(Set(m)).union(
        if (waited and not(m.n.in(handled)))
          Set({ answer: true, n: m.n, intent: m.intent, copy: false, kept: id })
        else Set()
      ),
      handled' = handled.union(Set(m.n)),
      met' = met.union(if (late) Set("resend_late") else Set())
                .union(if (lateRequest) Set("request_late") else Set()),
      clients' = clients, sent' = sent,
    }
  }
  // The server stops when it wrote the first of what a request makes, and neither the rest nor the
  // answer.
  action stop = {
    nondet m = network.filter(m => not(m.answer)).oneOf()
    all {
      not(SAME_TX),
      kept.filter(k => isGivenAgain(k, m.intent, clock + 1)) == Set(),
      event' = Stopped(m.n),
      clock' = clock + 1,
      made' = made.setBy(m.intent, x => x + 1),
      counts' = { ...counts, first: counts.first + 1 },
      network' = network.exclude(Set(m)),
      kept' = kept, handled' = handled, clients' = clients, sent' = sent, met' = met,
    }
  }

  action readAnswer = {
    nondet m = network.filter(m => m.answer).oneOf()
    all {
      event' = AnswerRead(m.n),
      clock' = clock + 1,
      clients' = clients.setBy(m.intent, c => { ...c, view: Answered }),
      network' = network.exclude(Set(m)),
      kept' = kept, made' = made, counts' = counts, handled' = handled, sent' = sent, met' = met,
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
      clients' = clients, sent' = sent, serverRests,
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
      clients' = clients, sent' = sent, serverRests,
    }
  }
  action answerLost(fault: str, silent: bool): bool = {
    nondet m = network.filter(m => m.answer).oneOf()
    all {
      fault.in(FAULTS),
      event' = AnswerLost({ n: m.n, silent: silent }),
      clock' = clock + 1,
      network' = network.exclude(Set(m)),
      // On a connection that looks open, the server takes the answer for delivered still.
      kept' = if (silent) kept else told(kept, m.kept, false),
      met' = met.union(Set(fault)),
      made' = made, counts' = counts, handled' = handled, clients' = clients, sent' = sent,
    }
  }

  action step = any {
    send,
    resend,
    resendLate,
    giveUp,
    handle,
    stop,
    readAnswer,
    requestLost,
    requestDoubled,
    answerLost("answer_lost_closed", false),
    answerLost("answer_lost_silent", true),
  }

  // The properties a contract keeps, each broken by a run in which what is looked for happened.
  val sought = SEEN == 0 or met.intersect(SEEKS) != Set()
  val atMostOnce = INTENTS.forall(i => made.get(i) <= 1) or not(sought)
  val onceAcknowledged =
    INTENTS.forall(i => clients.get(i).view == Answered implies made.get(i) >= 1) or not(sought)
  val matches = counts.first == counts.rest or not(sought)
  // Broken by a run worth showing when no run breaks the property.
  val noneSeen = not(and {
    INTENTS.forall(i => clients.get(i).view == Answered),
    network == Set(),
    met.intersect(SEEKS).size() >= SEEN,
  })
}
