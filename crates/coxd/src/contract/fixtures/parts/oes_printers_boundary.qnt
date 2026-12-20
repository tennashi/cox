// Map top (oes-v2.json) の oes <-> printers 境界を汎用化した共通モジュール
// 特定用途（キッチン伝票 / QR / 会計 / テスト印刷）を一切知らず、全印刷契約から共有される。
//   - module BoundaryTypes: 境界を行き来する汎用型（CorrelationId / Outcome / Envelope / ReplyMsg）
//   - module AsyncBoundary: 非同期・順不同の双方向チャネル（欠落・重複・遅延をここに集約）
//   - module PrinterDevice: 物理プリンタの純粋な動作（CorrelationId で冪等受付、通信欠落なし）

module BoundaryTypes {
  type CorrelationId = int
  type Outcome = Ok | Err
  type Envelope = { id: CorrelationId, payload: int }
  type ReplyMsg = { id: CorrelationId, outcome: Outcome }
}

module AsyncBoundary {
  import BoundaryTypes.*

  // 往路・復路ともに順不同集合（遅延・順序逆転を自然に表現）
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

  // 同じ CorrelationId の再送は冪等に無視
  action accept(id: CorrelationId, payload: int): bool = all {
    jobs' = if (jobs.keys().contains(id)) jobs else jobs.put(id, { payload: payload, state: JobPending }),
    paper' = paper,
  }

  // 紙に出す（不可逆、2 で飽和）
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

  // 印刷完了（Ok）で閉じる
  action completeWithOk(id: CorrelationId): bool = {
    val j = jobs.get(id)
    all {
      jobs.keys().contains(id),
      j.state == JobEmitted,
      jobs' = jobs.set(id, { ...j, state: JobClosed }),
      paper' = paper,
    }
  }

  // 未印刷失敗（Err）で閉じる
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
