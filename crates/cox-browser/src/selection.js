globalThis.coxSelection ??= (() => {
  const SKIPPED = new Set(['script', 'style', 'noscript', 'template', 'textarea', 'select', 'head',
    'title']);
  const TEX = 'annotation[encoding="application/x-tex"]';
  const TEX_SCRIPT = 'script[type^="math/tex"]';
  // What MathJax 2 draws a formula in, the outermost first.
  const MATHJAX2_DISPLAY = '.MathJax_Display, .MathJax_SVG_Display, .MJXc-display';
  const MATHJAX2 = `${MATHJAX2_DISPLAY}, .MathJax, .MathJax_SVG, .MathJax_CHTML, .mjx-chtml`;
  const MATH = `.katex-display, .katex, mjx-container, math, .MathJax_Preview, ${MATHJAX2}`;

  const styleOf = (element) => element.ownerDocument.defaultView.getComputedStyle(element);

  // The text of a formula's MathML, token after token, without the line
  // breaks its markup is written with.
  const tokens = (math) => {
    const walker = math.ownerDocument.createTreeWalker(math, NodeFilter.SHOW_TEXT);
    let text = '';
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (node.parentElement.closest('annotation, annotation-xml')) continue;
      const data = node.data.replace(/\s+/g, ' ');
      if (data !== ' ') text += data;
    }
    // The operators MathML writes and no one sees, as the one that applies
    // a function.
    return text.replace(/[⁡-⁤]/g, '').trim();
  };

  const sourceIn = (element) => {
    const tex = element.querySelector(TEX);
    if (tex) return tex.textContent;
    const math = element.localName === 'math' ? element : element.querySelector('math');
    return math ? tokens(math) : '';
  };

  // The formula `element` draws, when it is what a formula is drawn in.
  const mathOf = (element) => {
    if (!element.matches(MATH)) return null;
    if (element.localName === 'mjx-container') {
      return { source: sourceIn(element), display: element.getAttribute('display') === 'true' };
    }
    if (element.matches('.katex-display, .katex')) {
      return {
        source: sourceIn(element) || element.textContent,
        display: !!element.closest('.katex-display'),
      };
    }
    if (element.matches(MATHJAX2)) {
      const outer = element.closest(MATHJAX2_DISPLAY) || element;
      const script = outer.nextElementSibling;
      if (script && script.matches(TEX_SCRIPT)) {
        return { source: script.textContent, display: script.type.includes('mode=display') };
      }
      return { source: sourceIn(element), display: outer.matches(MATHJAX2_DISPLAY) };
    }
    if (element.localName === 'math') {
      return { source: sourceIn(element), display: element.getAttribute('display') === 'block' };
    }
    // What MathJax 2 shows until it has drawn the formula.
    return { source: '', display: false };
  };

  // The number the page draws before `item`, an item of a numbered list.
  const ordinalOf = (item) => {
    let ordinal = item.parentElement.start - 1;
    for (const sibling of item.parentElement.children) {
      if (sibling.localName !== 'li') continue;
      ordinal = sibling.hasAttribute('value') ? sibling.value : ordinal + 1;
      if (sibling === item) break;
    }
    return ordinal;
  };

  // Whether `range` selects any of the text of `element`: a range that
  // only ends at its edge selects none of it.
  const touches = (range, element) => {
    if (!element.textContent.trim()) return true;
    const whole = element.ownerDocument.createRange();
    whole.selectNode(element);
    const part = range.cloneRange();
    if (part.compareBoundaryPoints(Range.START_TO_START, whole) < 0) {
      part.setStart(whole.startContainer, whole.startOffset);
    }
    if (part.compareBoundaryPoints(Range.END_TO_END, whole) > 0) {
      part.setEnd(whole.endContainer, whole.endOffset);
    }
    return part.toString().trim() !== '';
  };

  const walk = (node, range, out) => {
    if (!range.intersectsNode(node)) return;
    if (node.nodeType === Node.TEXT_NODE) {
      const end = node === range.endContainer ? range.endOffset : node.data.length;
      const start = node === range.startContainer ? range.startOffset : 0;
      let text = node.data.slice(start, end);
      const keeps = node.parentElement
        && /^(pre|break-spaces)/.test(styleOf(node.parentElement).whiteSpace);
      if (!keeps) text = text.replace(/[ \t\n\r\f]+/g, ' ');
      if (text) out.push({ text });
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || SKIPPED.has(node.localName)) return;
    const style = styleOf(node);
    if (style.display === 'none') return;
    const math = mathOf(node);
    if (math) {
      if (math.source.trim() && touches(range, node)) out.push({ math });
      return;
    }
    if (style.userSelect === 'none') return;
    const head = {
      tag: node.localName,
      block: !/^(inline|contents|table-cell|ruby)/.test(style.display),
    };
    if (node.localName === 'a' && node.hasAttribute('href') && typeof node.href === 'string') {
      head.href = node.href;
    }
    if (node.localName === 'li' && node.parentElement?.localName === 'ol') {
      const ordinal = ordinalOf(node);
      if (ordinal > 0) head.ordinal = ordinal;
    }
    if (node.localName === 'pre') {
      const classes = `${node.className} ${node.querySelector('code')?.className ?? ''}`;
      const language = /\blang(?:uage)?-([\w+#.-]+)/.exec(classes);
      if (language) head.language = language[1];
    }
    out.push({ open: head });
    for (const child of node.childNodes) walk(child, range, out);
    out.push('close');
  };

  // What to walk for `range`: the formula or the `pre` it is inside, or
  // the words it is inside with what marks them, as a link or code, or
  // else what the block that holds it all holds.
  const rootsOf = (range) => {
    let root = range.commonAncestorContainer;
    if (root.nodeType !== Node.ELEMENT_NODE) root = root.parentElement;
    if (!root) return [];
    let math = null;
    for (let element = root; element; element = element.parentElement) {
      if (element.matches(MATH)) math = element;
    }
    if (math) return [math];
    const pre = root.closest('pre');
    if (pre) return [pre];
    let inline = null;
    for (let element = root; element.parentElement; element = element.parentElement) {
      if (!styleOf(element).display.startsWith('inline')) break;
      inline = element;
    }
    return inline ? [inline] : [...root.childNodes];
  };

  // The selection of `doc`, or of the first frame of its origin that has
  // one.
  const selectionIn = (doc) => {
    const selection = doc.getSelection();
    if (selection && !selection.isCollapsed) return selection;
    for (const frame of doc.querySelectorAll('iframe, frame')) {
      let inner = null;
      try { inner = frame.contentDocument; } catch (error) { inner = null; }
      const found = inner && selectionIn(inner);
      if (found) return found;
    }
    return null;
  };

  return {
    // What is selected, as a list in the order it reads: `{text}`,
    // `{math}`, and `{open}` with `'close'` around what an element holds.
    // Null when nothing the script can read is selected, as in a field.
    read() {
      const selection = selectionIn(document);
      if (!selection) return null;
      const out = [];
      for (let index = 0; index < selection.rangeCount; index += 1) {
        const range = selection.getRangeAt(index);
        if (range.collapsed) continue;
        for (const root of rootsOf(range)) walk(root, range, out);
      }
      return out.length ? out : null;
    },
  };
})();
