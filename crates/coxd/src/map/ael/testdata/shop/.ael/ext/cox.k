import ael
import regex

QUINT_NAME = "^[A-Za-z_][A-Za-z0-9_]*$"

type C4Kind = "person" | "system" | "container" | "external"
type Direction = "one_way" | "both"
type Sync = "sync" | "async"
type FaultStatus = "active" | "partial" | "off"
type StateKind = "persist" | "volatile" | "config" | "observed" | "outbound" | "inbound"
type MoveRole = "system" | "external" | "fault" | "bad"
type LinkRole = "precondition" | "result" | "stored" | "structure" | "reference" | "unguarded"
type Checker = "tlc" | "sim"

schema Evidence:
    abstract?: str
    basis?: str
    refs?: [str]

schema QuintState:
    var: str
    kind?: StateKind
    badge?: str
    says?: str
    note?: str

schema QuintObserves:
    name: str
    var?: str
    says?: str

schema Fault:
    id?: str
    name: str
    status: FaultStatus
    detail?: str
    basis?: str
    refs?: [str]
    actions?: [str]
    handled_by?: [str]

schema QuintMove:
    from?: str
    to?: str
    role?: MoveRole
    label?: str
    reply: bool = False
    lost: bool = False
    fault?: str
    boundary?: str

schema QuintSpot:
    within?: str
    has: str

schema CodePlace:
    code: str
    has?: str
    comment: bool = False
    until?: str

schema QuintLink:
    says: str
    role?: LinkRole
    gap_id?: str
    gap: bool = False
    note?: str
    quint?: [QuintSpot]
    code?: [CodePlace]

schema QuintPair:
    id: str
    symbols: [str]
    says?: str
    why?: str
    links?: [QuintLink]

schema ContractActor:
    comp: ael.ComponentRef
    module?: str
    states?: [QuintState]
    observes?: [QuintObserves]
    faults?: [Fault]
    note?: str

schema QuintUnverified:
    invariant: ael.InvariantRef
    says: str
    note?: str
    gap_id?: str

schema C4Role[ref: ael.ComponentRef]:
    target: ael.ComponentRef = ref
    role: C4Kind
    icon?: str
    place?: str
    place_name?: str
    runs_on?: str
    quint_module?: str
    quint_file?: str
    states?: [QuintState]
    observes?: [QuintObserves]
    faults?: [Fault]
    note?: str
    check:
        regex.match(quint_module, QUINT_NAME) if quint_module, "quint_module must be a Quint identifier"
        quint_file.endswith(".qnt") if quint_file, "quint_file must be a .qnt file"

schema BoundaryProfile[ref: ael.InterfaceRef]:
    target: ael.InterfaceRef = ref
    from_comp: ael.ComponentRef
    to_comp: ael.ComponentRef
    direction: Direction
    sync: Sync
    irreversible: bool = False
    correlation?: str
    protocol?: str
    quint_module?: str
    quint_file?: str
    states?: [QuintState]
    evidence?: {str: Evidence}
    faults?: [Fault]
    actions?: {str: QuintMove}
    check:
        from_comp.id != to_comp.id, "boundary endpoints must differ"
        regex.match(quint_module, QUINT_NAME) if quint_module, "quint_module must be a Quint identifier"
        quint_file.endswith(".qnt") if quint_file, "quint_file must be a .qnt file"

schema QuintContract[slug: str]:
    id: str = slug
    title: str
    about?: str
    requirement?: ael.RequirementRef
    file: str
    main: str
    checker: Checker = "tlc"
    actors: [ContractActor]
    boundaries?: [ael.InterfaceRef]
    actions?: {str: QuintMove}
    pairs?: [QuintPair]
    unverified?: [QuintUnverified]
    check:
        len(id) > 0, "contract id must be non-empty"
        file.endswith(".qnt"), "contract file must be a .qnt file"
        regex.match(main, QUINT_NAME), "main must be a Quint module name"
        len(actors) > 0, "contract must name its actors"

schema QuintCheck[ref: ael.InvariantRef]:
    target: ael.InvariantRef = ref
    contract: str
    contract_file?: str
    val: str
    reaches: [str]
    observes?: [str]
    check:
        len(contract) > 0, "contract must be non-empty"
        contract_file.endswith(".qnt") if contract_file, "contract_file must be a .qnt file"
        regex.match(val, QUINT_NAME), "val must be a Quint identifier"
        len(reaches) > 0, "reaches must list at least one reachability val"

schema Held[ref: ael.DecisionRef]:
    target: ael.DecisionRef = ref
    held_on: str
    revisit_when: str
    check:
        regex.match(held_on, "^[0-9]{4}-[0-9]{2}-[0-9]{2}$"), "held_on must be YYYY-MM-DD"
        len(revisit_when) > 0, "revisit_when must be non-empty"
