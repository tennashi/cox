// The shared modules that make the boundary oes <-> printers of the Map's top (oes-v2.json) general
// They know of no one use (kitchen slip / QR / bill / test print), and every contract of printing shares them.
//   - module BoundaryTypes: the general types that cross the boundary (CorrelationId / Outcome / Envelope / ReplyMsg)
//   - module AsyncBoundary: an asynchronous, unordered channel both ways (loss, duplication and delay are all here)
//   - module PrinterDevice: what the physical printer does alone (takes a CorrelationId idempotently, with no message lost)

module BoundaryTypes {
  type CorrelationId = int
  type Outcome = Ok | Err
  type Envelope = { id: CorrelationId, payload: int }
  type ReplyMsg = { id: CorrelationId, outcome: Outcome }
}

module AsyncBoundary {
  import BoundaryTypes.*

  // Both ways are unordered sets (which say delay and reordering as they are)
  var outbound: Set[Envelope]
  var inbound: Set[ReplyMsg]

  action init = all {
    outbound' = Set(),
    inbound' = Set(),
  }

  action unchanged = all {
    outbound' = outbound,
    inbound' = inbound,
  }

  action send(id: CorrelationId, payload: int): bool = all {
    outbound' = outbound.union(Set({ id: id, payload: payload })),
    inbound' = inbound,
  }

  action deliver(e: Envelope): bool = all {
    outbound.contains(e),
    outbound' = outbound.exclude(Set(e)),
    inbound' = inbound,
  }

  action dropOutbound: bool = {
    nondet e = outbound.oneOf()
    all {
      outbound' = outbound.exclude(Set(e)),
      inbound' = inbound,
    }
  }

  action reply(id: CorrelationId, outcome: Outcome): bool = all {
    outbound' = outbound,
    inbound' = inbound.union(Set({ id: id, outcome: outcome })),
  }

  action receive(m: ReplyMsg): bool = all {
    inbound.contains(m),
    outbound' = outbound,
    inbound' = inbound.exclude(Set(m)),
  }

  action dropInbound: bool = {
    nondet m = inbound.oneOf()
    all {
      outbound' = outbound,
      inbound' = inbound.exclude(Set(m)),
    }
  }
}

module PrinterDevice {
  import BoundaryTypes.*

  type JobState = JobPending | JobEmitted | JobClosed
  type PrinterJob = { payload: int, state: JobState }

  var jobs: CorrelationId -> PrinterJob
  var paper: int -> int

  action init = all {
    jobs' = Map(),
    paper' = Map(),
  }

  action unchanged = all {
    jobs' = jobs,
    paper' = paper,
  }

  def printedCount(payload: int): int =
    if (paper.keys().contains(payload)) paper.get(payload) else 0

  // A resend of the same CorrelationId is ignored idempotently
  action accept(id: CorrelationId, payload: int): bool = all {
    jobs' = if (jobs.keys().contains(id)) jobs else jobs.put(id, { payload: payload, state: JobPending }),
    paper' = paper,
  }

  // Puts it on paper (irreversible, counted up to 2)
  action emitPaper: bool = {
    nondet id = jobs.keys().oneOf()
    val j = jobs.get(id)
    val prev = printedCount(j.payload)
    all {
      j.state == JobPending,
      jobs' = jobs.set(id, { ...j, state: JobEmitted }),
      paper' = paper.put(j.payload, if (prev < 2) prev + 1 else prev),
    }
  }

  // Closes with Ok: printed
  action completeWithOk(id: CorrelationId): bool = {
    val j = jobs.get(id)
    all {
      jobs.keys().contains(id),
      j.state == JobEmitted,
      jobs' = jobs.set(id, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // Closes with Err: failed, not printed
  action rejectWithErr(id: CorrelationId): bool = {
    val j = jobs.get(id)
    all {
      jobs.keys().contains(id),
      j.state == JobPending,
      jobs' = jobs.set(id, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }
}
