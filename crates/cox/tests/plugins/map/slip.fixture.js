// A model that names its parts, as coxd tells one: a slip that staff
// issue, which our system asks a printer to print over a boundary that
// loses and repeats what it carries, and two runs of it that TLC found.

const FAULTS = [
  { id: "drop", name: "欠落（往路 / 復路）", status: "active", detail: "AsyncBoundary::dropOutbound / dropInbound", basis: "店舗 LAN の HTTP 断で確認が届かないことがある", refs: ["apps/printer-cloudprnt/src/cloudprnt.ts:82-96"], actions: ["dropOutbound", "AsyncBoundary::dropInbound"] },
  { id: "dup", name: "重複配送", status: "partial", actions: ["dupOutbound"] },
  { name: "相手の長期停止", status: "off" },
];

export const MODEL = {
  main: "PrintSlip",
  actors: [
    { id: "staff", name: "Store Staff", role: "person", map: "staff", observes: [{ name: "未解決の通知", var: "OesSlip::alerted", says: "Failed または Unknown の伝票" }] },
    {
      id: "oes",
      name: "OES v2",
      role: "system",
      module: "OesSlip",
      map: "oes",
      states: [{ var: "OesSlip::slips", kind: "persist" }, { var: "OesSlip::watching", kind: "volatile", says: "メモリ上の監視対象" }, "OesSlip::restarts"],
      faults: [{ id: "restart", name: "処理中の停止・再起動", status: "active", actions: ["restart"] }],
    },
    { id: "printer", name: "Receipt Printers", role: "outside", module: "PrinterDevice", map: "printers", states: ["PrinterDevice::jobs", { var: "PrinterDevice::paper", kind: "observed" }], observes: [{ name: "紙に出た枚数", var: "PrinterDevice::paper" }] },
  ],
  boundaries: [
    {
      id: "oes-printers",
      from: "oes",
      to: "printer",
      map: ["oes", "printers"],
      direction: "both",
      sync: "async",
      irreversible: true,
      correlation: "CorrelationId",
      protocol: "依頼と結果",
      module: "AsyncBoundary",
      states: [{ var: "AsyncBoundary::outbound", kind: "outbound" }, { var: "AsyncBoundary::inbound", kind: "inbound" }],
      evidence: { sync: { abstract: "送信・配送・結果通知が別ステップで進む", basis: "POST・GET・DELETE が別リクエスト", refs: ["apps/printer-cloudprnt/src/cloudprnt.ts:51-96"] } },
      faults: FAULTS,
    },
  ],
  lanes: {
    issue: { from: "staff", to: "oes", role: "external", label: "伝票を発行" },
    sendRequest: { from: "oes", to: "printer", role: "system", label: "依頼を送信", boundary: "oes-printers" },
    deliverRequest: { from: "oes", to: "printer", role: "external", boundary: "oes-printers" },
    dropOutbound: { from: "oes", to: "printer", lost: true, fault: "drop", boundary: "oes-printers" },
    receiveOk: { from: "printer", to: "oes", reply: true, boundary: "oes-printers" },
    restart: { from: "oes", to: "oes", role: "fault" },
  },
  state_cards: [
    {
      part: "oes",
      var: "OesSlip::slips",
      name: "slips",
      module: "OesSlip",
      type: "SlipId -> Slip",
      kind: "fsm",
      says: "発行された伝票の状態",
      fsm: {
        of: "SlipState",
        field: "state",
        nodes: ["Queued", "Printing", "Printed", "Failed", "Unknown"],
        edges: [
          { from: null, to: "Queued", op: "issue", says: "伝票を発行する" },
          { from: "Queued", to: "Printing", op: "startPrint" },
          { from: "Queued", to: "Failed", op: "failQueued" },
          { from: "Printing", to: "Printed", op: "onOk" },
          { from: "Printing", to: "Queued", op: "onErr" },
          { from: "Printing", to: "Failed", op: "onErr" },
          { from: "Printing", to: "Unknown", op: "onTimeout" },
          { from: "Printing", to: "Queued", op: "restartAndRequeue", fault: "restart" },
        ],
        terminal: ["Printed", "Failed", "Unknown"],
      },
    },
    { part: "oes", var: "OesSlip::watching", name: "watching", module: "OesSlip", type: "Set[SlipId]", kind: "set", mutations: [{ op: "startPrint", tag: "add" }, { op: "onOk", tag: "remove" }, { op: "restart", tag: "clear", fault: "restart" }, { op: "restartAndRequeue", tag: "clear", fault: "restart" }] },
    {
      part: "printer",
      var: "PrinterDevice::jobs",
      name: "jobs",
      module: "PrinterDevice",
      kind: "fsm",
      fsm: { of: "JobState", field: "state", nodes: ["JobPending", "JobEmitted", "JobClosed"], edges: [{ from: null, to: "JobPending", op: "accept" }, { from: "JobPending", to: "JobEmitted", op: "emitPaper" }, { from: "JobPending", to: "JobClosed", op: "rejectWithErr" }, { from: "JobEmitted", to: "JobClosed", op: "completeWithOk" }], terminal: ["JobClosed"] },
    },
    { part: "printer", var: "PrinterDevice::paper", name: "paper", module: "PrinterDevice", type: "int -> int", kind: "counter", mutations: [{ op: "emitPaper", tag: "inc" }] },
    { part: "oes-printers", var: "AsyncBoundary::outbound", name: "outbound", module: "AsyncBoundary", type: "Set[Envelope]", kind: "set", mutations: [{ op: "send", tag: "add" }, { op: "deliver", tag: "remove" }, { op: "dropOutbound", tag: "remove", fault: "drop" }] },
    { part: "oes-printers", var: "AsyncBoundary::inbound", name: "inbound", module: "AsyncBoundary", type: "Set[ReplyMsg]", kind: "set", mutations: [{ op: "reply", tag: "add" }, { op: "receive", tag: "remove" }] },
  ],
  action_calls: {
    issue: ["OesSlip::issue"],
    sendRequest: ["OesSlip::startPrint", "AsyncBoundary::send"],
    deliverRequest: ["AsyncBoundary::deliver", "PrinterDevice::accept"],
    dropOutbound: ["AsyncBoundary::dropOutbound"],
    emitPaper: ["PrinterDevice::emitPaper"],
    restart: ["OesSlip::restart"],
  },
  scene_calls: { SlipRequeueOnRestart: { restart: ["OesSlip::restartAndRequeue"] } },
};

const slip = (state, corrId) => `Map(1 -> { state: ${state}, retriesLeft: 0, corrId: ${corrId} })`;
const at = (slips, watching, outbound, jobs, paper) => ({ "OesSlip::slips": slips, "OesSlip::watching": watching, "AsyncBoundary::outbound": outbound, "PrinterDevice::jobs": jobs, "PrinterDevice::paper": paper, "OesSlip::alerted": "Set()" });

/// The slip is asked for, the request is lost on the way, and our system
/// restarts and forgets that it waits: nothing more happens.
export const STUTTER = {
  is: "breaks",
  checker: "tlc",
  distinct_states: 320,
  ending: "stuttering",
  steps: [
    { action: "init", changes: { "OesSlip::slips": "Map()", "OesSlip::watching": "Set()" }, state: at("Map()", "Set()", "Set()", "Map()", "Map()") },
    { action: "issue", changes: { "OesSlip::slips": slip("Queued", 0) }, state: at(slip("Queued", 0), "Set()", "Set()", "Map()", "Map()") },
    { action: "sendRequest", picks: { s: "1" }, changes: { "OesSlip::slips": slip("Printing", 1), "OesSlip::watching": "Set(1)", "AsyncBoundary::outbound": "Set({ id: 1, payload: 1 })" }, state: at(slip("Printing", 1), "Set(1)", "Set({ id: 1, payload: 1 })", "Map()", "Map()") },
    { action: "dropOutbound", changes: { "AsyncBoundary::outbound": "Set()" }, state: at(slip("Printing", 1), "Set(1)", "Set()", "Map()", "Map()") },
    { action: "restart", changes: { "OesSlip::watching": "Set()", "OesSlip::restarts": "1" }, state: at(slip("Printing", 1), "Set()", "Set()", "Map()", "Map()") },
  ],
};

/// The slip is printed, our system restarts and asks again, and it is
/// printed twice.
export const DOUBLE = {
  is: "breaks",
  checker: "tlc",
  distinct_states: 2678,
  ending: "violation",
  steps: [
    { action: "init", changes: {}, state: at("Map()", "Set()", "Set()", "Map()", "Map()") },
    { action: "issue", changes: { "OesSlip::slips": slip("Queued", 0) }, state: at(slip("Queued", 0), "Set()", "Set()", "Map()", "Map()") },
    { action: "sendRequest", changes: { "OesSlip::slips": slip("Printing", 1), "OesSlip::watching": "Set(1)" }, state: at(slip("Printing", 1), "Set(1)", "Set({ id: 1, payload: 1 })", "Map()", "Map()") },
    { action: "restart", changes: { "OesSlip::slips": slip("Queued", 1), "OesSlip::watching": "Set()" }, state: at(slip("Queued", 1), "Set()", "Set()", "Map()", "Map()") },
    { action: "PrinterDevice::emitPaper", changes: { "PrinterDevice::jobs": "Map(1 -> { payload: 1, state: JobEmitted }, 2 -> { payload: 1, state: JobEmitted })", "PrinterDevice::paper": "Map(1 -> 2)" }, state: at(slip("Queued", 1), "Set()", "Set()", "Map(1 -> { payload: 1, state: JobEmitted }, 2 -> { payload: 1, state: JobEmitted })", "Map(1 -> 2)") },
  ],
};

export const PROPERTIES = [
  { id: "no-double-print", says: "同じ伝票が紙に出るのは 1 回以下", kind: "safety", val: "noDoublePrint", status: "broken", reads_parts: ["oes", "printer", "oes-printers"], found: { is: "holds", checker: "tlc", distinct_states: 320 }, scenes: [{ module: "SlipRequeueOnRestart", says: "再起動で Queued に戻して再送する", found: DOUBLE }] },
  { id: "every-slip-lands", says: "発行された伝票はいずれ着地する", kind: "liveness", status: "broken", reads_parts: ["staff", "oes", "printer", "oes-printers"], found: STUTTER, scenes: [] },
  { id: "stays-landed", says: "着地した伝票は動かない", kind: "safety", status: "stale", reads_parts: ["oes"], found: { is: "stale" }, scenes: [] },
  { id: "alerts-seen", says: "未解決は店員に見える", status: "not_verified", reads_parts: ["staff"], scenes: [] },
];

/// The contract as the page reads it, as far as the workbench looks.
export const X = { name: "print-slip", title: "伝票印刷", model: MODEL, properties: PROPERTIES };
