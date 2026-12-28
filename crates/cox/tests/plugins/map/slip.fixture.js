// A model that names its parts, as coxd tells one: a slip that staff
// issue, which our system asks a printer to print over a boundary that
// loses and repeats what it carries, and two runs of it that TLC found.

const FAULTS = [
  { id: "drop", name: "Dropped (outbound / inbound)", status: "active", detail: "AsyncBoundary::dropOutbound / dropInbound", basis: "A cut of HTTP on the store's LAN can keep the confirmation from arriving", refs: ["apps/printer-cloudprnt/src/cloudprnt.ts:82-96"], actions: ["dropOutbound", "AsyncBoundary::dropInbound"] },
  { id: "dup", name: "Delivered twice", status: "partial", actions: ["dupOutbound"] },
  { name: "The other side down for long", status: "off" },
];

export const MODEL = {
  main: "PrintSlip",
  actors: [
    { id: "staff", name: "Store Staff", role: "person", map: "staff", observes: [{ name: "Unresolved alerts", var: "OesSlip::alerted", says: "Slips that are Failed or Unknown" }] },
    {
      id: "oes",
      name: "OES v2",
      role: "system",
      module: "OesSlip",
      map: "oes",
      states: [{ var: "OesSlip::slips", kind: "persist" }, { var: "OesSlip::watching", kind: "volatile", says: "Watched in memory" }, "OesSlip::restarts"],
      faults: [{ id: "restart", name: "Stopped and restarted amid work", status: "active", actions: ["restart"] }],
    },
    { id: "printer", name: "Receipt Printers", role: "outside", module: "PrinterDevice", map: "printers", states: ["PrinterDevice::jobs", { var: "PrinterDevice::paper", kind: "observed" }], observes: [{ name: "Sheets printed", var: "PrinterDevice::paper" }] },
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
      protocol: "Request and result",
      module: "AsyncBoundary",
      states: [{ var: "AsyncBoundary::outbound", kind: "outbound" }, { var: "AsyncBoundary::inbound", kind: "inbound" }],
      evidence: { sync: { abstract: "Sending, delivery and the result each go on in a step of their own", basis: "POST, GET and DELETE are requests of their own", refs: ["apps/printer-cloudprnt/src/cloudprnt.ts:51-96"] } },
      faults: FAULTS,
    },
  ],
  lanes: {
    issue: { from: "staff", to: "oes", role: "external", label: "Issue a slip" },
    sendRequest: { from: "oes", to: "printer", role: "system", label: "Send the request", boundary: "oes-printers" },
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
      says: "The state of a slip issued",
      fsm: {
        of: "SlipState",
        field: "state",
        nodes: ["Queued", "Printing", "Printed", "Failed", "Unknown"],
        edges: [
          { from: null, to: "Queued", op: "issue", says: "Issues a slip" },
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
  { id: "no-double-print", says: "A slip comes out on paper at most once", kind: "safety", val: "noDoublePrint", status: "broken", reads_parts: ["oes", "printer", "oes-printers"], found: { is: "holds", checker: "tlc", distinct_states: 320 }, scenes: [{ module: "SlipRequeueOnRestart", says: "On restart, puts it back to Queued and sends again", found: DOUBLE }] },
  { id: "every-slip-lands", says: "A slip issued lands in the end", kind: "liveness", status: "broken", reads_parts: ["staff", "oes", "printer", "oes-printers"], found: STUTTER, scenes: [] },
  { id: "stays-landed", says: "A slip that landed does not move", kind: "safety", status: "stale", reads_parts: ["oes"], found: { is: "stale" }, scenes: [] },
  { id: "alerts-seen", says: "The staff see what is unresolved", status: "not_verified", reads_parts: ["staff"], scenes: [] },
];

/// The contract as the page reads it, as far as the workbench looks.
export const X = { name: "print-slip", title: "Slip printing", model: MODEL, properties: PROPERTIES };
