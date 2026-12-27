// A small, safe calculator for the command bar: numbers, + - * / % ^,
// brackets, and a few functions. No eval (the CSP forbids it anyway).
//
// Grammar:
//   expr   = term (("+" | "-") term)*
//   term   = unary (("*" | "/" | "%" | "% of") unary)*
//   unary  = "-" unary | "+" unary | power
//   power  = atom postfix-percent? ("^" unary)?
//   atom   = number | name | name "(" expr ")" | "(" expr ")"

const FUNCS: Record<string, (x: number) => number> = {
  sqrt: Math.sqrt,
  abs: Math.abs,
  round: Math.round,
  floor: Math.floor,
  ceil: Math.ceil,
  ln: Math.log,
  log: Math.log10,
  sin: Math.sin,
  cos: Math.cos,
  tan: Math.tan,
  asin: Math.asin,
  acos: Math.acos,
  atan: Math.atan,
  exp: Math.exp,
  log2: Math.log2,
  cbrt: Math.cbrt,
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E };

const TRIG = new Set(["sin", "cos", "tan"]);

/** A number and how far off it may be. Only sin, cos and tan bring an error
 *  in: sin(pi) is 1.2e-16, because pi itself is rounded. It is carried along
 *  from there, so sums without them keep their exact values and a small real
 *  answer such as sin(30)/10000000 stays. */
type Val = { v: number; err: number };
/** 0 when nothing is left of `v` but its error. */
const dropNoise = ({ v, err }: Val): Val => (Math.abs(v) <= err ? { v: 0, err } : { v, err });
/** Past this, the angle's own rounding says nothing about the answer. */
const MOST_NOISE = 1e-9;
const EPS = Number.EPSILON;

const own = <T>(o: Record<string, T>, k: string): T | undefined => (Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined);

function applied(name: string, f: (x: number) => number, x: Val): Val {
  const v = f(x.v);
  if (TRIG.has(name)) return dropNoise({ v, err: Math.min(4 * EPS * Math.abs(x.v), MOST_NOISE) + x.err });
  if (!x.err) return { v, err: 0 };
  const off = Math.max(Math.abs(f(x.v + x.err) - v), Math.abs(f(x.v - x.err) - v));
  return { v, err: Number.isFinite(off) ? off : 0 };
}

type Tok = { t: "num"; v: number } | { t: "op"; v: string } | { t: "name"; v: string };

function tokenize(src: string): Tok[] | null {
  const out: Tok[] = [];
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (/\s/.test(c)) {
      i++;
    } else if (/[0-9.]/.test(c)) {
      // Thousands separators are allowed inside a number: 12,500.75
      const m = /^(\d{1,3}(,\d{3})+|\d*)(\.\d+)?/.exec(src.slice(i));
      if (!m || !m[0] || m[0] === ".") return null;
      out.push({ t: "num", v: Number(m[0].replace(/,/g, "")) });
      i += m[0].length;
    } else if ("+-*/%^()".includes(c)) {
      out.push({ t: "op", v: c });
      i++;
    } else if (c === "×" || c === "x" || c === "X") {
      // "3 x 4" and "3×4" mean multiply; a bare x elsewhere is not a name we know.
      out.push({ t: "op", v: "*" });
      i++;
    } else if (c === "−" || c === "–") {
      // Typographic minus (U+2212, as Aru formats negatives) and en dash (from Word).
      out.push({ t: "op", v: "-" });
      i++;
    } else if (c === "÷") {
      out.push({ t: "op", v: "/" });
      i++;
    } else if (/[a-z]/i.test(c)) {
      const m = /^[a-z][a-z0-9]*/i.exec(src.slice(i))!;
      out.push({ t: "name", v: m[0].toLowerCase() });
      i += m[0].length;
    } else {
      return null;
    }
  }
  return out;
}

/** The value of `src`, or null when it isn't a calculation. A bare number
 *  ("42") is not a calculation: the command bar would show it for every
 *  number typed. */
export function calc(src: string): number | null {
  const text = src
    .trim()
    .replace(/^=/, "")
    .replace(/\s*[=?]$/, "")
    .replace(/^(?:what(?:'s| is)|calc(?:ulate)?)\s+/i, "")
    .replace(/\*\*/g, "^");
  if (!text || text.length > 200) return null;
  const toks = tokenize(text);
  if (!toks || toks.length < 2) return null;
  if (!toks.some((t) => t.t === "op" || t.t === "name")) return null;
  let p = 0;
  const peek = () => toks[p];
  const isOp = (v: string) => peek()?.t === "op" && peek()!.v === v;

  /** "15% of 80" is 15/100*80: it binds like a multiplication, so
   *  "50% of 80 + 20" is 60, not 50% of 100. */
  const isPercentOf = () => {
    const next = toks[p + 1];
    return isOp("%") && next?.t === "name" && next.v === "of";
  };

  // Only a standalone postfix percentage is relative in addition/subtraction.
  type Operand = Val & { percent?: boolean };
  const times = (a: Val, b: Val): Val => ({ v: a.v * b.v, err: Math.abs(a.v) * b.err + Math.abs(b.v) * a.err });
  const over = (a: Val, b: Val): Val => ({ v: a.v / b.v, err: a.err / Math.abs(b.v) + (Math.abs(a.v) * b.err) / (b.v * b.v) });
  const expr = (): Val => {
    let left: Val = term();
    while (isOp("+") || isOp("-")) {
      const op = toks[p++].v;
      const r = term();
      const d = r.percent ? times(left, r) : r;
      const v = op === "+" ? left.v + d.v : left.v - d.v;
      const err = left.err + d.err;
      // A sum that should cancel leaves noise too: sin(pi/6) - 0.5.
      left = err ? dropNoise({ v, err: err + EPS * Math.max(Math.abs(left.v), Math.abs(d.v)) }) : { v, err: 0 };
    }
    return left;
  };
  const term = (): Operand => {
    let left = unary();
    while (isOp("*") || isOp("/") || isOp("%")) {
      if (isPercentOf()) {
        p += 2;
        left = times(over(left, { v: 100, err: 0 }), unary());
        continue;
      }
      const op = toks[p++].v;
      const r = unary();
      left = op === "*" ? times(left, r) : op === "/" ? over(left, r) : { v: left.v % r.v, err: left.err };
    }
    return left;
  };
  const unary = (): Operand => {
    if (isOp("-") || isOp("+")) {
      const op = toks[p++].v;
      const r = unary();
      return op === "-" ? { ...r, v: -r.v } : r;
    }
    return power();
  };
  const power = (): Operand => {
    let base = atom();
    const next = toks[p + 1];
    // Keep binary modulo when % is followed by the start of an operand.
    const percent = isOp("%") &&
      (!next || (next.t === "op" && ["+", "-", "*", "/", "^", ")"].includes(next.v)));
    if (percent) {
      p++;
      base = over(base, { v: 100, err: 0 });
    }
    if (isOp("^")) {
      p++;
      const to = unary().v;
      return applied("^", (x) => Math.pow(x, to), base);
    }
    return { ...base, percent };
  };
  const inBrackets = (): Val => {
    const v = expr();
    if (!isOp(")")) throw new Error("bracket");
    p++;
    return v;
  };
  const atom = (): Val => {
    const t = toks[p++];
    if (!t) throw new Error("end");
    if (t.t === "num") return { v: t.v, err: 0 };
    if (t.t === "op" && t.v === "(") return inBrackets();
    if (t.t === "name") {
      const c = own(CONSTS, t.v);
      if (c !== undefined) return { v: c, err: 0 };
      const f = own(FUNCS, t.v);
      if (f && isOp("(")) {
        p++;
        return applied(t.v, f, inBrackets());
      }
    }
    throw new Error("unexpected");
  };

  try {
    const { v } = expr();
    if (p !== toks.length || !Number.isFinite(v)) return null;
    return v;
  } catch {
    return null;
  }
}

/** A result for display: up to 12 significant digits, no float noise. */
export function formatCalc(v: number): string {
  if (!Number.isFinite(v)) return "--";
  // Negative zero formats as "-0"; it is just zero here.
  const n = v === 0 ? 0 : v;
  if (Number.isInteger(n) && Math.abs(n) < 1e15) return n.toLocaleString("en-US");
  const r = Number(n.toPrecision(12));
  if (Math.abs(r) >= 1e15 || (r !== 0 && Math.abs(r) < 1e-6)) return r.toExponential(6);
  return r.toLocaleString("en-US", { maximumFractionDigits: 10 });
}
