import ael
import ael.impl
import ael.ref

ael.Requirement("orders_reach_kitchen") {
    title = "Orders reach the kitchen"
    statement = "An order that staff send from the handy reaches the kitchen paper once, or staff learn that it did not."
}

ael.Component("staff") {
    title = "Staff"
    statement = "Staff take orders at the table and send them from the handy to the shop."
    external = True
    uses = [ael.Use(ref.component("handy")) { purpose = "Staff press every order on the handy." }]
}

ael.Component("handy") {
    title = "Handy"
    statement = "The handy is the ordering terminal staff carry, which sends an order again when no answer comes."
    external = True
    uses = [ael.Use(ref.component("orders")) { via = [ref.interface("handy_api")] }]
}

ael.Component("printers") {
    title = "Kitchen printers"
    statement = "Kitchen printers put each slip on paper and may do so without ever confirming it."
    external = True
    implements = [ref.interface("printer_poll")]
}

ael.Component("shop") {
    title = "Shop"
    statement = "The shop takes the orders of one store and prints the kitchen slips they cause."
}

ael.Component("core") {
    parent = ref.component("shop")
    title = "Store core"
    statement = "The store core decides every order of the store and queues the kitchen slips it causes."
    runtime = "bun_container"
    satisfies = [ref.requirement("orders_reach_kitchen")]
}

ael.Component("orders") {
    parent = ref.component("core")
    title = "Orders"
    statement = "The orders module accepts an order once and answers a repeated request with the first answer."
    implements = [ref.interface("handy_api")]
    uses = [ael.Use(ref.component("slips")) { purpose = "An accepted order queues its kitchen slip." }]
}

ael.Component("slips") {
    parent = ref.component("core")
    title = "Slips"
    statement = "The slips module queues one kitchen slip for each accepted order and hands it to the driver."
    consumes = [ref.interface("print_api")]
    preserves = [ref.invariant("slip_printed_once")]
    uses = [ael.Use(ref.component("printer_driver")) { via = [ref.interface("print_api")] }]
}

ael.Component("printer_driver") {
    parent = ref.component("shop")
    title = "Printer driver"
    statement = "The printer driver holds one execution for each slip and sends it to the kitchen printers."
    implements = [ref.interface("print_api")]
    consumes = [ref.interface("printer_poll")]
    uses = [ael.Use(ref.component("printers")) { via = [ref.interface("printer_poll")] }]
}

ael.Interface("handy_api") {
    title = "Handy to shop boundary"
    statement = "The handy sends an order over the store network and waits for the answer in the same exchange."
    mechanism = "api"
    preserves = [ref.invariant("no_duplicate_order")]
}

ael.Interface("print_api") {
    title = "Print API"
    statement = "The store core hands a slip to the printer driver and polls how the slip ended."
    mechanism = "api"
}

ael.Interface("printer_poll") {
    title = "Printer boundary"
    statement = "The printer driver sends each slip to a kitchen printer, which never takes a slip back."
    mechanism = "wire"
}

ael.State(ref.component("orders"), "accepted") {
    title = "Accepted orders"
    statement = "Accepted orders keep every order the shop took, with the answer it gave the handy."
    form = "store"
    persistence = "disk"
}

ael.Operation(ref.component("orders"), "place_order") {
    title = "Place order"
    statement = "Places an order once and answers a repeated request with the answer the first one was given."
    interface = ref.interface("handy_api")
    writes = [ref.component("orders").state("accepted")]
    preserves = [ref.invariant("no_duplicate_order")]
}

ael.Assumption("handy_resends_same_key") {
    title = "The handy resends with the same key"
    statement = "The handy sends a repeated order with the key of the first request, so the shop can tell them alike."
    if_broken = "A repeated order is accepted as a new one, and the kitchen cooks it twice."
}

ael.Invariant("no_duplicate_order") {
    title = "No duplicate order"
    statement = "The orders the shop accepts never outnumber the orders staff tried to send."
    scope = [ref.component("orders"), ref.interface("handy_api")]
    assumes = [ref.assumption("handy_resends_same_key")]
}

ael.Invariant("slip_printed_once") {
    title = "Slip printed once"
    statement = "The slips the kitchen printers put on paper never outnumber the orders the shop accepted."
    scope = [ref.component("slips"), ref.component("printer_driver")]
}

ael.Decision("answer_is_kept") {
    title = "The first answer is kept"
    statement = "The shop keeps the answer of each order and gives it again to a repeated request."
    rationale = "The handy cannot tell a lost answer from a lost request, so it sends again either way."
    governs = [ref.component("orders")]
}

impl.Bind(ref.component("orders")) { owns = [impl.glob("apps/core/src/orders/**")] }
impl.Bind(ref.component("slips")) { owns = [impl.glob("apps/core/src/slips/**")] }
impl.Bind(ref.component("core")) { owns = [impl.glob("apps/core/src/**")] }
impl.Bind(ref.component("printer_driver")) { owns = [impl.glob("apps/printer/src/**")] }

impl.Bind(ref.invariant("no_duplicate_order")) {
    verified_by = [impl.file("specs/quint/order/verify.qnt", "Model check of VerifyOrder; val noDuplicateOrderHolds.")]
}

impl.Bind(ref.invariant("slip_printed_once")) {
    verified_by = [impl.file("specs/quint/order/verify.qnt", "Model check of VerifyOrder; val slipPrintedOnceHolds.")]
    unverified = [impl.Gap { reason = "No test covers a printer that prints a slip and loses power before the driver hears of it." }]
}
