import ael.ref
import ext.cox

cox.C4Role(ref.component("staff")) { role = "person" }

cox.C4Role(ref.component("handy")) {
    role = "external"
    icon = "phone"
    place = "floor"
    place_name = "Shop floor"
    quint_module = "HandyDevice"
    observes = [cox.QuintObserves { name = "handyWishes", var = "wished", says = "How many orders staff tried to send." }]
}

cox.C4Role(ref.component("printers")) {
    role = "external"
    icon = "plug"
    place = "kitchen"
    place_name = "Kitchen"
}

cox.C4Role(ref.component("shop")) {
    role = "system"
    place = "device"
    place_name = "Store device"
    quint_module = "VerifyOrder"
    states = [cox.QuintState { var = "accepted", kind = "persist", says = "Orders the shop took." }]
}

cox.C4Role(ref.component("core")) { role = "container" }
cox.C4Role(ref.component("printer_driver")) { role = "container", runs_on = "Printer box" }

cox.BoundaryProfile(ref.interface("handy_api")) {
    from_comp = ref.component("handy")
    to_comp = ref.component("orders")
    direction = "both"
    sync = "sync"
    protocol = "HTTP on the store network"
    evidence = {
        direction = cox.Evidence { abstract = "The handy asks and the shop answers.", basis = "POST /orders", refs = ["apps/core/src/orders/rules.ts:1"] }
    }
    faults = [cox.Fault { id = "drop_answer", name = "The answer is lost", status = "active", actions = ["answerLost"] }]
    actions = {
        handySends = cox.QuintMove { from = "handy", to = "orders", role = "external", label = "Send order" }
        answerLost = cox.QuintMove { from = "orders", to = "handy", role = "fault", reply = True, lost = True, fault = "drop_answer" }
    }
}

cox.BoundaryProfile(ref.interface("printer_poll")) {
    from_comp = ref.component("printer_driver")
    to_comp = ref.component("printers")
    direction = "one_way"
    sync = "async"
    irreversible = True
}

cox.QuintContract("order") {
    title = "An order reaches the kitchen once"
    about = "What the shop promises of an order the handy sends, whatever is lost on the way."
    requirement = ref.requirement("orders_reach_kitchen")
    file = "specs/quint/order/verify.qnt"
    main = "VerifyOrder"
    actors = [
        cox.ContractActor { comp = ref.component("handy") }
        cox.ContractActor {
            comp = ref.component("shop")
            note = "The whole shop is one actor of this contract."
        }
        cox.ContractActor { comp = ref.component("printers") }
    ]
    boundaries = [ref.interface("handy_api"), ref.interface("printer_poll")]
    actions = {
        shopAccepts = cox.QuintMove { from = "orders", role = "system", label = "Accept order" }
        printerPrints = cox.QuintMove { from = "printer_driver", to = "printers", role = "system", boundary = "printer_poll" }
    }
    pairs = [
        cox.QuintPair {
            id = "accept-once"
            symbols = ["shopAccepts"]
            says = "The shop accepts an order only while fewer are accepted than wished."
            links = [
                cox.QuintLink {
                    says = "The guard of the accept."
                    role = "precondition"
                    quint = [cox.QuintSpot { within = "shopAccepts", has = "accepted < wished" }]
                    code = [cox.CodePlace { code = "apps/core/src/orders/rules.ts", has = "decidePlaceOrder" }]
                }
            ]
        }
    ]
    unverified = [
        cox.QuintUnverified {
            invariant = ref.invariant("no_duplicate_order")
            says = "The model has two orders at most."
            gap_id = "G1"
        }
    ]
}

cox.QuintCheck(ref.invariant("no_duplicate_order")) {
    contract = "order"
    val = "noDuplicateOrderHolds"
    reaches = ["orderAccepted"]
    observes = ["handyWishes", "accepted"]
}

cox.QuintCheck(ref.invariant("slip_printed_once")) {
    contract = "order"
    val = "slipPrintedOnceHolds"
    reaches = ["slipPrinted"]
}

cox.Held(ref.decision("answer_is_kept")) {
    held_on = "2026-12-22"
    revisit_when = "The handy can tell a lost answer from a lost request."
}
