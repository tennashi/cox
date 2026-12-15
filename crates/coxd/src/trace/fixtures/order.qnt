// An order placed with an idempotency key, over a network that loses
// messages: the client sends, times out and retries; the API places the
// order once for the key and answers the stored result to a retry.
module order {
  type View = Idle | Waiting | Unknown | Placed
  type Message = { src: str, dst: str, kind: str, key: str }

  var placed: int
  var keyState: str
  var client: { view: View, deadline: int }
  var network: Set[Message]
  var clock: int

  // Set to false to model an API that does not look the key up.
  pure val LOOKS_KEY_UP = true

  action init = all {
    placed' = 0,
    keyState' = "absent",
    client' = { view: Idle, deadline: 0 },
    network' = Set(),
    clock' = 0,
  }

  action clientSend = all {
    client.view == Idle,
    client' = { view: Waiting, deadline: clock + 5 },
    network' = network.union(Set({ src: "client", dst: "api", kind: "POST", key: "k1" })),
    placed' = placed,
    keyState' = keyState,
    clock' = clock + 1,
  }

  action apiHandle = {
    nondet m = network.filter(m => m.dst == "api").oneOf()
    all {
      placed' = if (LOOKS_KEY_UP and keyState == "done") placed else placed + 1,
      keyState' = "done",
      network' = network.exclude(Set(m)).union(Set({
        src: "api", dst: "client", key: m.key,
        kind: if (LOOKS_KEY_UP and keyState == "done") "200" else "201",
      })),
      client' = client,
      clock' = clock + 1,
    }
  }

  action dropMessage = {
    nondet m = network.oneOf()
    all {
      network' = network.exclude(Set(m)),
      placed' = placed,
      keyState' = keyState,
      client' = client,
      clock' = clock + 1,
    }
  }

  action clientTimeout = all {
    client.view == Waiting,
    clock >= client.deadline,
    client' = { view: Unknown, deadline: clock + 30 },
    network' = network,
    placed' = placed,
    keyState' = keyState,
    clock' = clock + 1,
  }

  action clientRetry = all {
    client.view == Unknown,
    client' = { view: Waiting, deadline: clock + 5 },
    network' = network.union(Set({ src: "client", dst: "api", kind: "POST", key: "k1" })),
    placed' = placed,
    keyState' = keyState,
    clock' = clock + 1,
  }

  action clientReceive = {
    nondet m = network.filter(m => m.dst == "client").oneOf()
    all {
      client.view != Idle,
      client' = { view: Placed, deadline: 0 },
      network' = network.exclude(Set(m)),
      placed' = placed,
      keyState' = keyState,
      clock' = clock + 1,
    }
  }

  action tick = all {
    clock' = clock + 1,
    placed' = placed, keyState' = keyState, client' = client, network' = network,
  }

  action step = any {
    clientSend, apiHandle, dropMessage, clientTimeout, clientRetry, clientReceive, tick,
  }

  val oneOrderPerKey = placed <= 1
  // A witness, to make the simulator show a run that retries after a
  // lost answer: "violated" when such a run is found.
  val neverRetriedAfterCommit = not(placed == 1 and client.view == Placed and clock > 8)
}
