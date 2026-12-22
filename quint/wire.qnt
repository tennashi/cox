// A wire between two parties, for any boundary of any contract: it names
// neither party, nor what the messages it carries mean.
//   - module WireTypes: the shape of one message on the wire
//   - module Wire: the way out and the way back. A loss happens here and
//     nowhere else. The wire keeps no order, so a message can be late, and
//     can overtake another.
// Quint has no packages: copy this file into the repository's specs, and
// import it once for each boundary, each with a NAME of its own:
//   import Wire(NAME = "handy") as HandyWire from "../wire"

module WireTypes {
  // `id` joins a request and its replies, `tag` says which kind of message
  // it is, and `data` is what it carries. The importer says what they mean.
  type WireMsg = { id: int, tag: str, data: int }
}

module Wire {
  import WireTypes.*

  // Which boundary's wire this is: it keeps two imports of this module apart.
  const NAME: str

  var outbound: Set[WireMsg]
  var inbound: Set[WireMsg]

  // Both ways start empty.
  action init = all {
    outbound' = Set(),
    inbound' = Set(),
  }

  // The wire stays as it is.
  action unchanged = all {
    outbound' = outbound,
    inbound' = inbound,
  }

  // Puts a message on the way out.
  action send(m: WireMsg): bool = all {
    outbound' = outbound.union(Set(m)),
    inbound' = inbound,
  }

  // Hands a message on the way out to the other party.
  action deliver(m: WireMsg): bool = all {
    outbound.contains(m),
    outbound' = outbound.exclude(Set(m)),
    inbound' = inbound,
  }

  // Takes a message on the way out, and puts its reply on the way back.
  action answer(req: WireMsg, rep: WireMsg): bool = all {
    outbound.contains(req),
    outbound' = outbound.exclude(Set(req)),
    inbound' = inbound.union(Set(rep)),
  }

  // A message on the way out is lost.
  action dropOutbound(m: WireMsg): bool = all {
    outbound.contains(m),
    outbound' = outbound.exclude(Set(m)),
    inbound' = inbound,
  }

  // Puts a message on the way back.
  action reply(m: WireMsg): bool = all {
    outbound' = outbound,
    inbound' = inbound.union(Set(m)),
  }

  // Puts the reply to a message on the way back once more, and leaves the
  // message on the way out: the same message delivered again.
  action redeliver(req: WireMsg, rep: WireMsg): bool = all {
    outbound.contains(req),
    outbound' = outbound,
    inbound' = inbound.union(Set(rep)),
  }

  // Takes a message on the way back.
  action receive(m: WireMsg): bool = all {
    inbound.contains(m),
    outbound' = outbound,
    inbound' = inbound.exclude(Set(m)),
  }

  // Takes several messages on the way back at once.
  action receiveAll(ms: Set[WireMsg]): bool = all {
    outbound' = outbound,
    inbound' = inbound.exclude(ms),
  }

  // A message on the way back is lost.
  action dropInbound(m: WireMsg): bool = all {
    inbound.contains(m),
    outbound' = outbound,
    inbound' = inbound.exclude(Set(m)),
  }

  // Whether a message of `id` is still on the way out or on the way back.
  def inFlight(id: int): bool =
    outbound.exists(m => m.id == id) or inbound.exists(m => m.id == id)
}
