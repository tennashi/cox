// How a line of code is cut to be drawn, by what coxd says of it: what
// its syntax says each stretch of it is, and which words of it a change
// replaced (see `reading/colors.rs` of coxd).

// The stretches of the line `text`, in order: each with its `text`, `what`
// it is, by its name, or null, and whether it is of a word that `changed`.
// `colors` are `[from, to, what]`, and `words` `[from, to]`, each in order
// and none over another, by columns in UTF-16 units, as a string has them.
function stretchesOf(text, colors = [], words = []) {
  const cuts = new Set([0, text.length]);
  for (const [from, to] of [...colors, ...words]) cuts.add(from).add(to);
  const at = [...cuts].filter((cut) => cut <= text.length).sort((a, b) => a - b);
  let color = 0;
  let word = 0;
  return at.slice(0, -1).map((from, n) => {
    while (color < colors.length && colors[color][1] <= from) color++;
    while (word < words.length && words[word][1] <= from) word++;
    return {
      text: text.slice(from, at[n + 1]),
      what: color < colors.length && colors[color][0] <= from ? colors[color][2] : null,
      changed: word < words.length && words[word][0] <= from,
    };
  });
}

export { stretchesOf };
