// Map top (oes-v2.json) と 1 対 1 に対応する非同期伝票印刷の抽象仕様
//   - module types:   境界（oes <-> printers の線）を行き来する型
//   - module Oes:     OES（1 つの箱）の状態と操作（paper / Printer はスコープ外で参照不可）
//   - module Printer: プリンタ（外部・物理）の状態と操作（Oes はスコープ外で参照不可）
//   - module System:  境界の配線と、システム全体の最終結果の約束（安全性・活性）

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

  // 外から見える OES 側の派生値
  val issued = slips.keys()
  val alerted =
    slips.keys().filter(s => slips.get(s).state == Failed or slips.get(s).state == Unknown)

  // 1. 伝票を発行する
  action issue(maxSlips: int, maxRetries: int): bool = {
    nondet r = 0.to(maxRetries).oneOf()
    val s = slips.keys().size() + 1
    all {
      s <= maxSlips,
      slips' = slips.put(s, { state: Queued, retriesLeft: r, attempt: 0 }),
      nextAttempt' = nextAttempt,
    }
  }

  // 2. 印刷を依頼する（Queued -> Printing、新しい attempt ID を払い出す）
  action startPrint(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Queued,
      slips' = slips.set(s, { ...cur, state: Printing, attempt: nextAttempt }),
      nextAttempt' = nextAttempt + 1,
    }
  }

  // 3. 成功通知（Ack）を受けて完了にする
  action onAck(s: SlipId): bool = {
    val cur = slips.get(s)
    all {
      slips.keys().contains(s),
      cur.state == Printing,
      slips' = slips.set(s, { ...cur, state: Printed }),
      nextAttempt' = nextAttempt,
    }
  }

  // 4a. 送信前に失敗する（期限切れ・候補スキップなど）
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

  // 4b. 未印刷失敗（Nack）を受ける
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

  // 5. 応答が来ないまま見切る（Unknown）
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

  // JobPending: 依頼受領済み、未印刷
  // JobEmitted: 紙を 1 枚出した（完了通知はまだ）
  // JobClosed:  処理終了（通知済み、または途中で黙って放棄）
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

  // OES からの印刷依頼を受け取る
  action accept(a: AttemptId, s: SlipId): bool = all {
    jobs' = jobs.put(a, { slip: s, state: JobPending }),
    paper' = paper,
  }

  // 1. 紙に出す（1 依頼につき最大 1 回、2 で飽和）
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

  // 2. 紙に出したあと成功通知（Ack）を送って閉じる
  action completeWithAck(a: AttemptId): bool = {
    val j = jobs.get(a)
    all {
      jobs.keys().contains(a),
      j.state == JobEmitted,
      jobs' = jobs.set(a, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // 3. 紙を出さず失敗（Nack）を送って閉じる
  action rejectWithNack(a: AttemptId): bool = {
    val j = jobs.get(a)
    all {
      jobs.keys().contains(a),
      j.state == JobPending,
      jobs' = jobs.set(a, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // 4. 応答を返さずに黙る（紙に出る前でも出た後でも起きうる）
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

  // 境界（Printer -> Oes の応答チャネル）
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- OES 側の動き（配線）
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

  // ---- Printer 側の動き（配線）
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

  // ---- 最終結果の約束（外から見える観測のみ）
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // 約束 1（安全性）: どの時点でも、同じ伝票が紙に出るのは 1 回以下
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // 約束 2（活性・A案）: OES が動き続ける限り、全伝票がいつか着地し、ずっと留まる
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// 壊した場面 1: timeout を外す（プリンタが黙ると Printing のまま止まる）
module NoTimeout {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // 境界（Printer -> Oes の応答チャネル）
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- OES 側の動き（配線）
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

  // ---- Printer 側の動き（配線）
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

  // ---- 最終結果の約束（外から見える観測のみ）
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // 約束 1（安全性）: どの時点でも、同じ伝票が紙に出るのは 1 回以下
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // 約束 2（活性・A案）: OES が動き続ける限り、全伝票がいつか着地し、ずっと留まる
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// 壊した場面 2: timeout でやり直しが残っていれば再送してしまう（二重印刷）
module RetryOnTimeout {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // 境界（Printer -> Oes の応答チャネル）
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- OES 側の動き（配線）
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

  // ---- Printer 側の動き（配線）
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

  // ---- 最終結果の約束（外から見える観測のみ）
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // 約束 1（安全性）: どの時点でも、同じ伝票が紙に出るのは 1 回以下
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // 約束 2（活性・A案）: OES が動き続ける限り、全伝票がいつか着地し、ずっと留まる
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}

// 壊した場面 3: Nack のたびに、残り回数を減らさず同じ依頼のままやり直す（終わらない）
module RetryForever {
  import types.*
  import Oes as Oes
  import Printer as Printer

  pure val MAX_SLIPS = 2
  pure val MAX_RETRIES = 1

  // 境界（Printer -> Oes の応答チャネル）
  var replies: AttemptId -> Reply

  action init = all {
    Oes::init,
    Printer::init,
    replies' = Map(),
  }

  // ---- OES 側の動き（配線）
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

  // ---- Printer 側の動き（配線）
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

  // ---- 最終結果の約束（外から見える観測のみ）
  def accounted(s: SlipId): bool =
    Printer::printedCount(s) >= 1 or Oes::alerted.contains(s)

  // 約束 1（安全性）: どの時点でも、同じ伝票が紙に出るのは 1 回以下
  val noDoublePrint = Oes::issued.forall(s => Printer::printedCount(s) <= 1)

  // 約束 2（活性・A案）: OES が動き続ける限り、全伝票がいつか着地し、ずっと留まる
  val allAccounted = Oes::issued.forall(s => accounted(s))
  val vars = (Oes::slips, Oes::nextAttempt, Printer::jobs, Printer::paper, replies)
  temporal livenessA = weakFair(oesProgress, vars) implies eventually(always(allAccounted))
}
