// Contract 1: the top specification of printing slips (with the shared boundary AsyncBoundary + PrinterDevice)

module OesSlip {
  import BoundaryTypes.* from "./oes_printers_boundary"

  type SlipId = int
  type SlipState = Queued | Printing | Printed | Failed | Unknown
  type Slip = { state: SlipState, retriesLeft: int, corrId: CorrelationId }

  var slips: SlipId -> Slip
  var nextId: CorrelationId
  var watching: Set[SlipId]
  var restarts: int

  action init = all {
    slips' = Map(),
    nextId' = 1,
    watching' = Set(),
    restarts' = 0,
  }

  action unchanged = all {
    slips' = slips,
    nextId' = nextId,
    watching' = watching,
    restarts' = restarts,
  }

  val issued = slips.keys()
  val alerted =
    slips.keys().filter(s => slips.get(s).state == Failed or slips.get(s).state == Unknown)
  val printingSlips =
    slips.keys().filter(s => slips.get(s).state == Printing)

  action issue(maxSlips: int, maxRetries: int): bool = {
    nondet r = 0.to(maxRetries).oneOf()
    val s = slips.keys().size() + 1
    all {
      s <= maxSlips,
      slips' = slips.put(s, { state: Queued, retriesLeft: r, corrId: 0 }),
      nextId' = nextId,
      watching' = watching,
      restarts' = restarts,
    }
  }

  action startPrint(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Queued,
      slips' = slips.set(s, { ...cur, state: Printing, corrId: nextId }),
      nextId' = nextId + 1,
      watching' = watching.union(Set(s)),
      restarts' = restarts,
    }
  }

  action onOk(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      watching.contains(s),
      slips' = slips.set(s, { ...cur, state: Printed }),
      nextId' = nextId,
      watching' = watching.exclude(Set(s)),
      restarts' = restarts,
    }
  }

  action failQueued: bool = {
    nondet s = slips.keys().oneOf()
    val cur = slips.get(s)
    all {
      cur.state == Queued,
      slips' = if (cur.retriesLeft > 0)
                 slips.set(s, { ...cur, state: Queued, retriesLeft: cur.retriesLeft - 1 })
               else
                 slips.set(s, { ...cur, state: Failed }),
      nextId' = nextId,
      watching' = watching,
      restarts' = restarts,
    }
  }

  action onErr(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      watching.contains(s),
      slips' = if (cur.retriesLeft > 0)
                 slips.set(s, { ...cur, state: Queued, retriesLeft: cur.retriesLeft - 1 })
               else
                 slips.set(s, { ...cur, state: Failed }),
      nextId' = nextId,
      watching' = watching.exclude(Set(s)),
      restarts' = restarts,
    }
  }

  action onTimeout(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      watching.contains(s),
      slips' = slips.set(s, { ...cur, state: Unknown }),
      nextId' = nextId,
      watching' = watching.exclude(Set(s)),
      restarts' = restarts,
    }
  }

  action restart(maxRestarts: int): bool = all {
    restarts < maxRestarts,
    slips' = slips,
    nextId' = nextId,
    watching' = Set(),
    restarts' = restarts + 1,
  }

  action recover: bool = all {
    printingSlips.exclude(watching).size() > 0,
    slips' = slips,
    nextId' = nextId,
    watching' = watching.union(printingSlips),
    restarts' = restarts,
  }

  action restartAndRequeue(maxRestarts: int): bool = all {
    restarts < maxRestarts,
    slips' = slips.keys().mapBy(s =>
      if (slips.get(s).state == Printing)
        { ...slips.get(s), state: Queued }
      else
        slips.get(s)
    ),
    nextId' = nextId,
    watching' = Set(),
    restarts' = restarts + 1,
  }
}

module SlipWithRecover {
  import BoundaryTypes.* from "./oes_printers_boundary"
  import AsyncBoundary as Boundary from "./oes_printers_boundary"
  import PrinterDevice as Printer from "./oes_printers_boundary"
  import OesSlip as OesSlip

  pure val MAX_SLIPS = 1
  pure val MAX_RETRIES = 1
  pure val MAX_RESTARTS = 1

  action init = all { OesSlip::init, Printer::init, Boundary::init }
  action issue = all { OesSlip::issue(MAX_SLIPS, MAX_RETRIES), Printer::unchanged, Boundary::unchanged }

  action sendRequest = {
    nondet s = OesSlip::slips.keys().oneOf()
    val id = OesSlip::nextId
    all { OesSlip::startPrint(s), Boundary::send(id, s), Printer::unchanged }
  }

  action deliverRequest = {
    nondet e = Boundary::outbound.oneOf()
    all { Boundary::deliver(e), Printer::accept(e.id, e.payload), OesSlip::unchanged }
  }

  action dupOutbound = {
    nondet e = Boundary::outbound.oneOf()
    all { Printer::accept(e.id, e.payload), Boundary::unchanged, OesSlip::unchanged }
  }

  action dropOutbound = all { Boundary::dropOutbound, OesSlip::unchanged, Printer::unchanged }
  action emitPaper = all { Printer::emitPaper, OesSlip::unchanged, Boundary::unchanged }

  action sendOk = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::completeWithOk(id), Boundary::reply(id, Ok), OesSlip::unchanged }
  }

  action sendErr = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::rejectWithErr(id), Boundary::reply(id, Err), OesSlip::unchanged }
  }

  action receiveOk = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Ok }
    all { Boundary::receive(m), OesSlip::onOk(s), Printer::unchanged }
  }

  action receiveErr = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Err }
    all { Boundary::receive(m), OesSlip::onErr(s), Printer::unchanged }
  }

  action dropInbound = all { Boundary::dropInbound, OesSlip::unchanged, Printer::unchanged }
  action failQueued = all { OesSlip::failQueued, Printer::unchanged, Boundary::unchanged }

  action timeout = {
    nondet s = OesSlip::slips.keys().oneOf()
    all { OesSlip::onTimeout(s), Boundary::unchanged, Printer::unchanged }
  }

  action recover = all { OesSlip::recover, Printer::unchanged, Boundary::unchanged }
  action restart = all { OesSlip::restart(MAX_RESTARTS), Printer::unchanged, Boundary::unchanged }

  action oesProgress = any { sendRequest, receiveOk, failQueued, receiveErr, timeout, recover }
  action boundaryStep = any { deliverRequest, dupOutbound, dropOutbound, dropInbound }
  action printerStep = any { emitPaper, sendOk, sendErr }
  action step = any { issue, oesProgress, boundaryStep, printerStep, restart }

  def accounted(s: int): bool = Printer::printedCount(s) >= 1 or OesSlip::alerted.contains(s)
  val noDoublePrint = OesSlip::issued.forall(s => Printer::printedCount(s) <= 1)
  val allAccounted = OesSlip::issued.forall(s => accounted(s))
  val vars = (OesSlip::slips, OesSlip::nextId, OesSlip::watching, OesSlip::restarts, Printer::jobs, Printer::paper, Boundary::outbound, Boundary::inbound)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

module SlipNoRecover {
  import BoundaryTypes.* from "./oes_printers_boundary"
  import AsyncBoundary as Boundary from "./oes_printers_boundary"
  import PrinterDevice as Printer from "./oes_printers_boundary"
  import OesSlip as OesSlip

  pure val MAX_SLIPS = 1
  pure val MAX_RETRIES = 1
  pure val MAX_RESTARTS = 1

  action init = all { OesSlip::init, Printer::init, Boundary::init }
  action issue = all { OesSlip::issue(MAX_SLIPS, MAX_RETRIES), Printer::unchanged, Boundary::unchanged }

  action sendRequest = {
    nondet s = OesSlip::slips.keys().oneOf()
    val id = OesSlip::nextId
    all { OesSlip::startPrint(s), Boundary::send(id, s), Printer::unchanged }
  }

  action deliverRequest = {
    nondet e = Boundary::outbound.oneOf()
    all { Boundary::deliver(e), Printer::accept(e.id, e.payload), OesSlip::unchanged }
  }

  action dupOutbound = {
    nondet e = Boundary::outbound.oneOf()
    all { Printer::accept(e.id, e.payload), Boundary::unchanged, OesSlip::unchanged }
  }

  action dropOutbound = all { Boundary::dropOutbound, OesSlip::unchanged, Printer::unchanged }
  action emitPaper = all { Printer::emitPaper, OesSlip::unchanged, Boundary::unchanged }

  action sendOk = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::completeWithOk(id), Boundary::reply(id, Ok), OesSlip::unchanged }
  }

  action sendErr = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::rejectWithErr(id), Boundary::reply(id, Err), OesSlip::unchanged }
  }

  action receiveOk = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Ok }
    all { Boundary::receive(m), OesSlip::onOk(s), Printer::unchanged }
  }

  action receiveErr = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Err }
    all { Boundary::receive(m), OesSlip::onErr(s), Printer::unchanged }
  }

  action dropInbound = all { Boundary::dropInbound, OesSlip::unchanged, Printer::unchanged }
  action failQueued = all { OesSlip::failQueued, Printer::unchanged, Boundary::unchanged }

  action timeout = {
    nondet s = OesSlip::slips.keys().oneOf()
    all { OesSlip::onTimeout(s), Boundary::unchanged, Printer::unchanged }
  }

  action restart = all { OesSlip::restart(MAX_RESTARTS), Printer::unchanged, Boundary::unchanged }

  action oesProgress = any { sendRequest, receiveOk, failQueued, receiveErr, timeout }
  action boundaryStep = any { deliverRequest, dupOutbound, dropOutbound, dropInbound }
  action printerStep = any { emitPaper, sendOk, sendErr }
  action step = any { issue, oesProgress, boundaryStep, printerStep, restart }

  def accounted(s: int): bool = Printer::printedCount(s) >= 1 or OesSlip::alerted.contains(s)
  val noDoublePrint = OesSlip::issued.forall(s => Printer::printedCount(s) <= 1)
  val allAccounted = OesSlip::issued.forall(s => accounted(s))
  val vars = (OesSlip::slips, OesSlip::nextId, OesSlip::watching, OesSlip::restarts, Printer::jobs, Printer::paper, Boundary::outbound, Boundary::inbound)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

module SlipRequeueOnRestart {
  import BoundaryTypes.* from "./oes_printers_boundary"
  import AsyncBoundary as Boundary from "./oes_printers_boundary"
  import PrinterDevice as Printer from "./oes_printers_boundary"
  import OesSlip as OesSlip

  pure val MAX_SLIPS = 1
  pure val MAX_RETRIES = 1
  pure val MAX_RESTARTS = 1

  action init = all { OesSlip::init, Printer::init, Boundary::init }
  action issue = all { OesSlip::issue(MAX_SLIPS, MAX_RETRIES), Printer::unchanged, Boundary::unchanged }

  action sendRequest = {
    nondet s = OesSlip::slips.keys().oneOf()
    val id = OesSlip::nextId
    all { OesSlip::startPrint(s), Boundary::send(id, s), Printer::unchanged }
  }

  action deliverRequest = {
    nondet e = Boundary::outbound.oneOf()
    all { Boundary::deliver(e), Printer::accept(e.id, e.payload), OesSlip::unchanged }
  }

  action dupOutbound = {
    nondet e = Boundary::outbound.oneOf()
    all { Printer::accept(e.id, e.payload), Boundary::unchanged, OesSlip::unchanged }
  }

  action dropOutbound = all { Boundary::dropOutbound, OesSlip::unchanged, Printer::unchanged }
  action emitPaper = all { Printer::emitPaper, OesSlip::unchanged, Boundary::unchanged }

  action sendOk = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::completeWithOk(id), Boundary::reply(id, Ok), OesSlip::unchanged }
  }

  action sendErr = {
    nondet id = Printer::jobs.keys().oneOf()
    all { Printer::rejectWithErr(id), Boundary::reply(id, Err), OesSlip::unchanged }
  }

  action receiveOk = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Ok }
    all { Boundary::receive(m), OesSlip::onOk(s), Printer::unchanged }
  }

  action receiveErr = {
    nondet s = OesSlip::slips.keys().oneOf()
    val m = { id: OesSlip::slips.get(s).corrId, outcome: Err }
    all { Boundary::receive(m), OesSlip::onErr(s), Printer::unchanged }
  }

  action dropInbound = all { Boundary::dropInbound, OesSlip::unchanged, Printer::unchanged }
  action failQueued = all { OesSlip::failQueued, Printer::unchanged, Boundary::unchanged }

  action timeout = {
    nondet s = OesSlip::slips.keys().oneOf()
    all { OesSlip::onTimeout(s), Boundary::unchanged, Printer::unchanged }
  }

  action restart = all { OesSlip::restartAndRequeue(MAX_RESTARTS), Printer::unchanged, Boundary::unchanged }

  action oesProgress = any { sendRequest, receiveOk, failQueued, receiveErr, timeout }
  action boundaryStep = any { deliverRequest, dupOutbound, dropOutbound, dropInbound }
  action printerStep = any { emitPaper, sendOk, sendErr }
  action step = any { issue, oesProgress, boundaryStep, printerStep, restart }

  def accounted(s: int): bool = Printer::printedCount(s) >= 1 or OesSlip::alerted.contains(s)
  val noDoublePrint = OesSlip::issued.forall(s => Printer::printedCount(s) <= 1)
  val allAccounted = OesSlip::issued.forall(s => accounted(s))
  val vars = (OesSlip::slips, OesSlip::nextId, OesSlip::watching, OesSlip::restarts, Printer::jobs, Printer::paper, Boundary::outbound, Boundary::inbound)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}
