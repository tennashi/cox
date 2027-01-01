// A lane of a contract whose step goes on, by `legs`, after its own move.

// biome-ignore lint/suspicious/noThenProperty: it is what a contract calls how a step goes on.
export const goingOn = (lane, ...legs) => ({ ...lane, then: legs });
