// An abstract specification of printing slips asynchronously, one to one with the Map's top (oes-v2.json)
//   - module types:   the types that cross the boundary (the line oes <-> printers)
//   - module Oes:     the state and the operations of OES (one box): paper and Printer are out of scope, and cannot be named
//   - module Printer: the state and the operations of the printer (outside, physical): Oes is out of scope, and cannot be named
//   - module System:  the wiring of the boundary, and what the whole system promises of its outcome (safety and liveness)

module types {
  type SlipId = int
  type AttemptId = int
  type Reply = Ack | Nack
}

module Oes {
  import types.*

  type SlipState = Queued | Printing | Printed | Failed | Unknown
  type Slip = { state: SlipState, retriesLeft: int, attempt: AttemptId }

  var slips: SlipId -> Slip
  var nextAttempt: AttemptId

  action init = all {
    slips' = Map(),
    nextAttempt' = 1,
  }

  action unchanged = all {
    slips' = slips,
    nextAttempt' = nextAttempt,
  }

  // What is seen of OES from outside, derived
  val issued = slips.keys()
  val alerted =
    slips.keys().filter(s => slips.get(s).state == Failed or slips.get(s).state == Unknown)

  // 1. Issues a slip
  action issue(maxSlips: int, maxRetries: int): bool = {
    nondet r = 0.to(maxRetries).oneOf()
    val s = slips.keys().size() + 1
    all {
      s <= maxSlips,
      slips' = slips.put(s, { state: Queued, retriesLeft: r, attempt: 0 }),
      nextAttempt' = nextAttempt,
    }
  }

  // 2. Asks for the print (Queued -> Printing, with a new attempt ID)
  action startPrint(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Queued,
      slips' = slips.set(s, { ...cur, state: Printing, attempt: nextAttempt }),
      nextAttempt' = nextAttempt + 1,
    }
  }

  // 3. Takes the Ack, and is done
  action onAck(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      slips' = slips.set(s, { ...cur, state: Printed }),
      nextAttempt' = nextAttempt,
    }
  }

  // 4a. Fails before sending (expired, candidate skipped, and so on)
  action failQueued: bool = {
    nondet s = slips.keys().oneOf()
    val cur = slips.get(s)
    all {
      cur.state == Queued,
      slips' = if (cur.retriesLeft > 0)
                 slips.set(s, { ...cur, state: Queued, retriesLeft: cur.retriesLeft - 1 })
               else
                 slips.set(s, { ...cur, state: Failed }),
      nextAttempt' = nextAttempt,
    }
  }

  // 4b. Takes the Nack: failed, and not printed
  action onNack(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      slips' = if (cur.retriesLeft > 0)
                 slips.set(s, { ...cur, state: Queued, retriesLeft: cur.retriesLeft - 1 })
               else
                 slips.set(s, { ...cur, state: Failed }),
      nextAttempt' = nextAttempt,
    }
  }

  // 5. Gives up with no answer (Unknown)
  action onTimeout(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      slips' = slips.set(s, { ...cur, state: Unknown }),
      nextAttempt' = nextAttempt,
    }
  }
}

module Printer {
  import types.*

  // JobPending: asked for, not printed
  // JobEmitted: one sheet of paper is out (not yet said to be done)
  // JobClosed:  over (answered, or dropped on the way without a word)
  type JobState = JobPending | JobEmitted | JobClosed
  type PrinterJob = { slip: SlipId, state: JobState }

  var jobs: AttemptId -> PrinterJob
  var paper: SlipId -> int

  action init = all {
    jobs' = Map(),
    paper' = Map(),
  }

  action unchanged = all {
    jobs' = jobs,
    paper' = paper,
  }

  def printedCount(s: SlipId): int =
    if (paper.keys().contains(s)) paper.get(s) else 0

  // Takes what OES asks to print
  action accept(a: AttemptId, s: SlipId): bool = all {
    jobs' = jobs.put(a, { slip: s, state: JobPending }),
    paper' = paper,
  }

  // 1. Puts it on paper (at most once for each attempt, counted up to 2)
  action emitPaper: bool = {
    nondet a = jobs.keys().oneOf()
    val j = jobs.get(a)
    val prev = printedCount(j.slip)
    all {
      j.state == JobPending,
      jobs' = jobs.set(a, { ...j, state: JobEmitted }),
      paper' = paper.put(j.slip, if (prev < 2) prev + 1 else prev),
    }
  }

  // 2. Once it is on paper, sends the Ack and closes
  action completeWithAck(a: AttemptId): bool = {
    val j = jobs.get(a)
    all {
      jobs.keys().contains(a),
      j.state == JobEmitted,
      jobs' = jobs.set(a, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // 3. Puts nothing on paper, sends the Nack and closes
  action rejectWithNack(a: AttemptId): bool = {
    val j = jobs.get(a)
    all {
      jobs.keys().contains(a),
      j.state == JobPending,
      jobs' = jobs.set(a, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // 4. Goes silent with no answer (before the paper is out, or after)
  action dropSilent: bool = {
    nondet a = jobs.keys().oneOf()
    val j = jobs.get(a)
    all {
      j.state == JobPending or j.state == JobEmitted,
      jobs' = jobs.set(a, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }
}

module System {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // The boundary (the channel of answers, Printer -> Oes)
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- What OES does (wiring)
  action issue = all {
    Oes::issue(MAX_SLIPS, MAX_RETRIES),
    Printer::unchanged,
    replies' = replies,
  }

  action requestPrint = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::nextAttempt
    all {
      Oes::startPrint(s),
      Printer::accept(a, s),
      replies' = replies,
    }
  }

  action receiveAck = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Ack,
      Oes::onAck(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action failQueued = all {
    Oes::failQueued,
    Printer::unchanged,
    replies' = replies,
  }

  action receiveNack = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Nack,
      Oes::onNack(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action timeout = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      not(replies.keys().contains(a)),
      Oes::onTimeout(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  // ---- What Printer does (wiring)
  action emitPaper = all {
    Printer::emitPaper,
    Oes::unchanged,
    replies' = replies,
  }

  action sendAck = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::completeWithAck(a),
      Oes::unchanged,
      replies' = replies.put(a, Ack),
    }
  }

  action reject = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::rejectWithNack(a),
      Oes::unchanged,
      replies' = replies.put(a, Nack),
    }
  }

  action dropSilent = all {
    Printer::dropSilent,
    Oes::unchanged,
    replies' = replies,
  }

  action oesProgress = any { requestPrint, receiveAck, failQueued, receiveNack, timeout }
  action printerStep = any { emitPaper, sendAck, reject, dropSilent }
  action step = any { issue, oesProgress, printerStep }

  // ---- What is promised of the outcome (only what is seen from outside)
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // Promise 1 (safety): at no time is one slip on paper more than once
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // Promise 2 (liveness, plan A): as long as OES goes on, every slip lands in the end, and stays
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// Broken scene 1: no timeout (once the printer goes silent, it stays Printing)
module NoTimeout {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // The boundary (the channel of answers, Printer -> Oes)
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- What OES does (wiring)
  action issue = all {
    Oes::issue(MAX_SLIPS, MAX_RETRIES),
    Printer::unchanged,
    replies' = replies,
  }

  action requestPrint = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::nextAttempt
    all {
      Oes::startPrint(s),
      Printer::accept(a, s),
      replies' = replies,
    }
  }

  action receiveAck = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Ack,
      Oes::onAck(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action failQueued = all {
    Oes::failQueued,
    Printer::unchanged,
    replies' = replies,
  }

  action receiveNack = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Nack,
      Oes::onNack(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action timeout = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      not(replies.keys().contains(a)),
      Oes::onTimeout(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  // ---- What Printer does (wiring)
  action emitPaper = all {
    Printer::emitPaper,
    Oes::unchanged,
    replies' = replies,
  }

  action sendAck = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::completeWithAck(a),
      Oes::unchanged,
      replies' = replies.put(a, Ack),
    }
  }

  action reject = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::rejectWithNack(a),
      Oes::unchanged,
      replies' = replies.put(a, Nack),
    }
  }

  action dropSilent = all {
    Printer::dropSilent,
    Oes::unchanged,
    replies' = replies,
  }

  action oesProgress = any { requestPrint, receiveAck, failQueued, receiveNack }
  action printerStep = any { emitPaper, sendAck, reject, dropSilent }
  action step = any { issue, oesProgress, printerStep }

  // ---- What is promised of the outcome (only what is seen from outside)
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // Promise 1 (safety): at no time is one slip on paper more than once
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // Promise 2 (liveness, plan A): as long as OES goes on, every slip lands in the end, and stays
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// Broken scene 2: a timeout sends again while retries are left (printed twice)
module RetryOnTimeout {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // The boundary (the channel of answers, Printer -> Oes)
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- What OES does (wiring)
  action issue = all {
    Oes::issue(MAX_SLIPS, MAX_RETRIES),
    Printer::unchanged,
    replies' = replies,
  }

  action requestPrint = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::nextAttempt
    all {
      Oes::startPrint(s),
      Printer::accept(a, s),
      replies' = replies,
    }
  }

  action receiveAck = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Ack,
      Oes::onAck(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action failQueued = all {
    Oes::failQueued,
    Printer::unchanged,
    replies' = replies,
  }

  action receiveNack = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Nack,
      Oes::onNack(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action timeout = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      not(replies.keys().contains(a)),
      Oes::slips.get(s).state == Oes::Printing,
      Oes::slips' = if (Oes::slips.get(s).retriesLeft > 0)
                      Oes::slips.set(s, { ...Oes::slips.get(s), state: Oes::Queued, retriesLeft: Oes::slips.get(s).retriesLeft - 1 })
                    else
                      Oes::slips.set(s, { ...Oes::slips.get(s), state: Oes::Unknown }),
      Oes::nextAttempt' = Oes::nextAttempt,
      Printer::unchanged,
      replies' = replies,
    }
  }

  // ---- What Printer does (wiring)
  action emitPaper = all {
    Printer::emitPaper,
    Oes::unchanged,
    replies' = replies,
  }

  action sendAck = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::completeWithAck(a),
      Oes::unchanged,
      replies' = replies.put(a, Ack),
    }
  }

  action reject = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::rejectWithNack(a),
      Oes::unchanged,
      replies' = replies.put(a, Nack),
    }
  }

  action dropSilent = all {
    Printer::dropSilent,
    Oes::unchanged,
    replies' = replies,
  }

  action oesProgress = any { requestPrint, receiveAck, failQueued, receiveNack, timeout }
  action printerStep = any { emitPaper, sendAck, reject, dropSilent }
  action step = any { issue, oesProgress, printerStep }

  // ---- What is promised of the outcome (only what is seen from outside)
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // Promise 1 (safety): at no time is one slip on paper more than once
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // Promise 2 (liveness, plan A): as long as OES goes on, every slip lands in the end, and stays
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// Broken scene 3: each Nack retries the same attempt, with no fewer retries left (never ends)
module RetryForever {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // The boundary (the channel of answers, Printer -> Oes)
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- What OES does (wiring)
  action issue = all {
    Oes::issue(MAX_SLIPS, MAX_RETRIES),
    Printer::unchanged,
    replies' = replies,
  }

  action requestPrint = {
    nondet s = Oes::slips.keys().oneOf()
    val cur = Oes::slips.get(s)
    val a = if (cur.attempt > 0) cur.attempt else Oes::nextAttempt
    all {
      cur.state == Oes::Queued,
      Oes::slips' = Oes::slips.set(s, { ...cur, state: Oes::Printing, attempt: a }),
      Oes::nextAttempt' = if (cur.attempt > 0) Oes::nextAttempt else Oes::nextAttempt + 1,
      Printer::accept(a, s),
      replies' = replies,
    }
  }

  action receiveAck = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Ack,
      Oes::onAck(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  action failQueued = all {
    Oes::failQueued,
    Printer::unchanged,
    replies' = replies,
  }

  action receiveNack = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      replies.keys().contains(a),
      replies.get(a) == Nack,
      Oes::slips.get(s).state == Oes::Printing,
      Oes::slips' = Oes::slips.set(s, { ...Oes::slips.get(s), state: Oes::Queued }),
      Oes::nextAttempt' = Oes::nextAttempt,
      Printer::unchanged,
      replies' = replies,
    }
  }

  action timeout = {
    nondet s = Oes::slips.keys().oneOf()
    val a = Oes::slips.get(s).attempt
    all {
      not(replies.keys().contains(a)),
      Oes::onTimeout(s),
      Printer::unchanged,
      replies' = replies,
    }
  }

  // ---- What Printer does (wiring)
  action emitPaper = all {
    Printer::emitPaper,
    Oes::unchanged,
    replies' = replies,
  }

  action sendAck = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::completeWithAck(a),
      Oes::unchanged,
      replies' = replies.put(a, Ack),
    }
  }

  action reject = {
    nondet a = Printer::jobs.keys().oneOf()
    all {
      Printer::rejectWithNack(a),
      Oes::unchanged,
      replies' = replies.put(a, Nack),
    }
  }

  action dropSilent = all {
    Printer::dropSilent,
    Oes::unchanged,
    replies' = replies,
  }

  action oesProgress = any { requestPrint, receiveAck, receiveNack }
  action printerStep = any { reject }
  action step = any { issue, oesProgress, printerStep }

  // ---- What is promised of the outcome (only what is seen from outside)
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // Promise 1 (safety): at no time is one slip on paper more than once
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // Promise 2 (liveness, plan A): as long as OES goes on, every slip lands in the end, and stays
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}
