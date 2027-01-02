"""What Cox reads of a repository beside its AEL entities: the C4 role of a
component, the profile of a boundary, a Quint contract and its checks, and
a decision that is held. A repository says them in its `.cox/` folder, a
KCL package that depends on this one, and names an AEL entity by a
reference of this package, which has the kind and the id that `ael`
gives the entity.
"""
import regex

schema Ref:
    kind: str
    id: str
    check:
        len(id) > 0, "a reference must name an entity"

schema ComponentRef(Ref):
    kind: "component" = "component"

schema InterfaceRef(Ref):
    kind: "interface" = "interface"

schema InvariantRef(Ref):
    kind: "invariant" = "invariant"

schema RequirementRef(Ref):
    kind: "requirement" = "requirement"

schema DecisionRef(Ref):
    kind: "decision" = "decision"

component = lambda slug: str -> ComponentRef {
    ComponentRef { id = slug }
}

interface = lambda slug: str -> InterfaceRef {
    InterfaceRef { id = slug }
}

invariant = lambda slug: str -> InvariantRef {
    InvariantRef { id = slug }
}

requirement = lambda slug: str -> RequirementRef {
    RequirementRef { id = slug }
}

decision = lambda slug: str -> DecisionRef {
    DecisionRef { id = slug }
}

QUINT_NAME = "^[A-Za-z_][A-Za-z0-9_]*$"

type C4Kind = "person" | "system" | "container" | "external" | "library"
type Direction = "one_way" | "both"
type Sync = "sync" | "async"
type FaultStatus = "active" | "partial" | "off"
type StateKind = "persist" | "volatile" | "config" | "observed" | "outbound" | "inbound"
type MoveRole = "system" | "external" | "fault" | "bad"
type LinkRole = "precondition" | "result" | "stored" | "structure" | "reference" | "unguarded"
type Checker = "tlc" | "sim"
type AssumptionState = "unconfirmed" | "substituted"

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
    code?: [CodePlace]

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

schema CodeName:
    name: str
    kind?: str

schema QuintPair:
    id: str
    symbols: [str]
    code?: CodeName
    says?: str
    why?: str
    links?: [QuintLink]

schema QuintAssumption:
    id: str
    symbols: [str]
    says?: str
    why?: str
    state?: AssumptionState
    links?: [QuintLink]

schema ContractActor:
    comp: ComponentRef
    module?: str
    states?: [QuintState]
    observes?: [QuintObserves]
    faults?: [Fault]
    note?: str

schema ContractBoundary:
    # Each message over it is one arrow, from the step that sends it to the one
    # that takes it out of a state of kind outbound or inbound.
    interface: InterfaceRef
    states?: [QuintState]
    faults?: [Fault]
    actions?: {str: QuintMove}
    flight?: bool

schema QuintUnverified:
    invariant: InvariantRef
    says: str
    note?: str
    gap_id?: str

schema C4Role[ref: ComponentRef]:
    target: ComponentRef = ref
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
        not place and not place_name and not runs_on if role == "library", "a library runs where each container that links it runs: take place, place_name and runs_on out of its C4Role"

schema BoundaryProfile[ref: InterfaceRef]:
    target: InterfaceRef = ref
    from_comp: ComponentRef
    to_comp: ComponentRef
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

schema QuintInside:
    """A second model of a contract, one level in: the actor `of` in the
    parts it is made of, with what passes between them and what may go wrong
    there. It is held to the same promises: each `QuintCheck` of the contract
    names a `val` that `main` here has too, and `reaches` says, by the
    invariant's id, which states a run is to come to in this model.
    """
    of: ComponentRef
    file: str
    main: str
    checker: Checker = "tlc"
    actors: [ContractActor]
    boundaries?: [InterfaceRef | ContractBoundary]
    actions?: {str: QuintMove}
    pairs?: [QuintPair]
    assumptions?: [QuintAssumption]
    unverified?: [QuintUnverified]
    reaches: {str: [str]}
    check:
        file.endswith(".qnt"), "the file of inside must be a .qnt file"
        regex.match(main, QUINT_NAME), "the main of inside must be a Quint module name"
        len(actors) > 0, "inside must name its actors"
        all actor in actors { actor.comp.id != of.id }, "inside is of the parts of `of`: name those among its actors, not `of`"

schema QuintContract[slug: str]:
    id: str = slug
    title: str
    about?: str
    requirement?: RequirementRef
    file: str
    main: str
    checker: Checker = "tlc"
    actors: [ContractActor]
    boundaries?: [InterfaceRef | ContractBoundary]
    actions?: {str: QuintMove}
    pairs?: [QuintPair]
    assumptions?: [QuintAssumption]
    unverified?: [QuintUnverified]
    inside?: QuintInside
    check:
        len(id) > 0, "contract id must be non-empty"
        file.endswith(".qnt"), "contract file must be a .qnt file"
        regex.match(main, QUINT_NAME), "main must be a Quint module name"
        len(actors) > 0, "contract must name its actors"
        any actor in actors { actor.comp.id == inside.of.id } if inside, "inside must be of an actor of the contract"

schema QuintCheck[ref: InvariantRef]:
    target: InvariantRef = ref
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

schema Held[ref: DecisionRef]:
    target: DecisionRef = ref
    held_on: str
    revisit_when: str
    check:
        regex.match(held_on, "^[0-9]{4}-[0-9]{2}-[0-9]{2}$"), "held_on must be YYYY-MM-DD"
        len(revisit_when) > 0, "revisit_when must be non-empty"
