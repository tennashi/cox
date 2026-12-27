module VerifyOrder {
  var accepted: int
  var wished: int
  var printed: int

  action init = all { accepted' = 0, wished' = 0, printed' = 0 }
  action handySends = all { wished < 2, wished' = wished + 1, accepted' = accepted, printed' = printed }
  action shopAccepts = all { accepted < wished, accepted' = accepted + 1, wished' = wished, printed' = printed }
  action printerPrints = all { printed < accepted, printed' = printed + 1, accepted' = accepted, wished' = wished }
  action step = any { handySends, shopAccepts, printerPrints }

  val noDuplicateOrderHolds = accepted <= wished
  val slipPrintedOnceHolds = printed <= accepted
  val orderAccepted = accepted > 0
  val slipPrinted = printed > 0
}
