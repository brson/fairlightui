import Fairlight

/-!
# The oracle

Reads queries, one JSON object per line, from the file named on the command
line, and writes one answer per line to stdout, in order:

```
{"satisfies": [W, T]}  →  bool    (satisfies)
{"accepts": [W, V]}    →  bool    (accepts)
{"conforms": [V, T]}   →  bool    (conforms)
{"join": [T, T]}       →  T       (Ty.join)
{"widened": T}         →  T       (Ty.widened)
{"of": V}              →  T       (Ty.of)
{"fits": [T, T]}       →  bool    (fits)
{"binary": [O, T, T]}  →  [T, bool]  (binTy: the type and whether refused)
{"eval": [O, V, V]}    →  V | null   (evalBin)
{"expr": [[[N, T, V], …], E]}  →  [T, bool, [V | null, …]]
                          (synth, of the names typed, and evalAll, of them
                           holding the values: every outcome a run could have,
                           a refusal, for its value or its size, null)
{"check": [[[N, T], …], W, E]}  →  bool  (checkAt, of the names typed)
{"key": [[[N, T], …], E]}  →  bool  (keySays, of the names typed)
{"isKey": V}           →  bool    (Value.isKey)
{"complete": [[[N, T], …], W, E]}  →  [bool, bool]
                          (whether E is plain, the theorems' expressions, and
                           whether a complete check should say something:
                           checkAt, or not sureAt)
{"completeKey": [[[N, T], …], E]}  →  [bool, bool]
                          (the same of a `for`'s key: keySays, or unsure)
{"widens": [[[N, V], …], [[N, V], …], W | "nothing", E, E']}  →  bool
                          (widens, of the names holding the first values as
                           written and the second as edited: whether E' is E
                           with whole numbers made bare only where the walk
                           makes them fractions or factors, and each name
                           used only where what it holds may become what it
                           holds edited; see `Fairlight/Places.lean`)
{"unread": [[[N, V], …], [[N, V], …], E, E']}  →  bool
                          (unread, of the names as `widens` has them: whether
                           E' is inert or E' is E edited for a factor, so that
                           a `let` nothing reads, bound to E', refuses only
                           where it did)
{"derive": E}          →  [V, [span, …]] | null
                          (evalT of the concrete calculus, and the leaves of
                           its derivation; see `Fairlight/Derive/Concrete.lean`)
{"agree": [[[N, CV], …], E]}  →  [bool, CV | null, [V | null, …]] | null
                          (E of the calculus, with the names holding the
                           concrete values, run both ways: whether the
                           checker's evalAll has what the calculus made, of
                           its kind, or a failure where it made nothing;
                           null outside what both have; see
                           `Fairlight/Bridge.lean`)
{"summary": [[C, …], …]}  →  [S, [S, …], S, S]
                          (pieces of text, each a list of code points: the
                           TextSummary.of of all of it, of each piece, and
                           the add of the pieces' from the left and from the
                           right; S is [bytes, chars, utf16, row, column,
                           first, last, longest]; see `Fairlight/Text.lean`)
```

Terms are encoded as `Fairlight/Json.lean` says.
`crates/fairlightui-formal-tests` asks the Rust the same questions and
compares.
-/

open Lean (Json)
open Fairlight

/-- Names and the values they hold, as `[[N, V], …]`. -/
def bound (j : Json) : Except String (List (String × Value)) := do
  (← j.getArr?).toList.mapM fun x => do
    let (n, x) ← pair x
    return ((← n.getStr?), (← Value.fromJson x))

def Fairlight.TextSummary.toJson (s : TextSummary) : Json :=
  Json.arr (#[s.bytes, s.chars, s.utf16, s.lines.row, s.lines.column, s.firstLineChars,
    s.lastLineChars, s.longestLineChars].map Lean.toJson)

/-- Pieces of text, each as `[C, …]` of its chars' code points. -/
def pieces (j : Json) : Except String (List (List Char)) := do
  (← j.getArr?).toList.mapM fun p => do
    (← p.getArr?).toList.mapM fun c => return Char.ofNat (← c.getNat?)

def answer (q : Json) : Except String Json := do
  let (k, v) ← single q
  match k with
  | "satisfies" =>
    let (w, t) ← pair v
    return Json.bool (satisfies (← Want.fromJson w) (← Ty.fromJson t))
  | "accepts" =>
    let (w, x) ← pair v
    return Json.bool (accepts (← Want.fromJson w) (← Value.fromJson x))
  | "conforms" =>
    let (x, t) ← pair v
    return Json.bool (conforms (← Value.fromJson x) (← Ty.fromJson t))
  | "join" =>
    let (a, b) ← pair v
    return ((← Ty.fromJson a).join (← Ty.fromJson b)).toJson
  | "widened" => return (← Ty.fromJson v).widened.toJson
  | "of" => return (Ty.of (← Value.fromJson v)).toJson
  | "binary" =>
    let (op, x, y) ← triple v
    let (t, refused) := binTy (← op.getStr?) (← Ty.fromJson x) (← Ty.fromJson y)
    return Json.arr #[t.toJson, Json.bool refused]
  | "eval" =>
    let (op, a, b) ← triple v
    return match evalBin (← op.getStr?) (← Value.fromJson a) (← Value.fromJson b) with
      | some r => r.toJson
      | none => Json.null
  | "expr" =>
    let (vars, e) ← pair v
    let vars ← (← vars.getArr?).toList.mapM fun x => triple x
    let types ← vars.mapM fun (n, t, _) => return ((← n.getStr?), (← Ty.fromJson t))
    let values ← vars.mapM fun (n, _, x) => return ((← n.getStr?), (← Value.fromJson x))
    let e ← Expr.fromJson e
    let (t, refused) := synth types e
    let outcomes := (evalAll values e).map fun o => match o with
      | .ok r => r.toJson
      | .refused | .past => Json.null
    return Json.arr #[t.toJson, Json.bool refused, Json.arr outcomes.toArray]
  | "check" =>
    let (vars, w, e) ← triple v
    let types ← (← vars.getArr?).toList.mapM fun x => do
      let (n, t) ← pair x
      return ((← n.getStr?), (← Ty.fromJson t))
    return Json.bool (checkAt types (← Want.fromJson w) (← Expr.fromJson e))
  | "key" =>
    let (vars, e) ← pair v
    let types ← (← vars.getArr?).toList.mapM fun x => do
      let (n, t) ← pair x
      return ((← n.getStr?), (← Ty.fromJson t))
    return Json.bool (keySays types (← Expr.fromJson e))
  | "complete" =>
    let (vars, w, e) ← triple v
    let types ← (← vars.getArr?).toList.mapM fun x => do
      let (n, t) ← pair x
      return ((← n.getStr?), (← Ty.fromJson t))
    let w ← Want.fromJson w
    let e ← Expr.fromJson e
    return Json.arr #[Json.bool (e.plain types), Json.bool (checkAt types w e || !e.sureAt types w)]
  | "completeKey" =>
    let (vars, e) ← pair v
    let types ← (← vars.getArr?).toList.mapM fun x => do
      let (n, t) ← pair x
      return ((← n.getStr?), (← Ty.fromJson t))
    let e ← Expr.fromJson e
    return Json.arr #[Json.bool (e.plain types), Json.bool (keySays types e || (synth types e).1.unsure)]
  | "isKey" => return Json.bool (← Value.fromJson v).isKey
  | "widens" =>
    match ← v.getArr? with
    | #[vars, vars', w, e, e'] =>
      let env ← bound vars
      let env' ← bound vars'
      let made ← if w == "nothing" then pure At.nothing else At.want <$> Want.fromJson w
      return Json.bool (widens env env' made (← Expr.fromJson e) (← Expr.fromJson e'))
    | _ => throw s!"expected [names, names edited, want, E, E']: {v.compress}"
  | "unread" =>
    match ← v.getArr? with
    | #[vars, vars', e, e'] =>
      return Json.bool (unread (← bound vars) (← bound vars') (← Expr.fromJson e) (← Expr.fromJson e'))
    | _ => throw s!"expected [names, names edited, E, E']: {v.compress}"
  | "derive" => return Derive.deriveAnswer (← Derive.cexpr v)
  | "agree" =>
    let (vars, e) ← pair v
    let env ← (← vars.getArr?).toList.mapM fun x => do
      let (n, cv) ← pair x
      return ((← n.getStr?), (← Bridge.cvalFromJson cv))
    return Bridge.answer env (← Derive.cexpr e)
  | "summary" =>
    let ps ← pieces v
    let sums := ps.map TextSummary.of
    return Json.arr #[(TextSummary.of ps.flatten).toJson, Json.arr (sums.map (·.toJson)).toArray,
      (sums.foldl TextSummary.add TextSummary.zero).toJson,
      (sums.foldr TextSummary.add TextSummary.zero).toJson]
  | "fits" =>
    let (a, b) ← pair v
    return Json.bool (fits (← Ty.fromJson a) (← Ty.fromJson b))
  | k => throw s!"unknown query: {k}"

def main (args : List String) : IO UInt32 := do
  let [path] := args
    | IO.eprintln "usage: fairlight-oracle QUERIES.jsonl"; return 2
  let out ← IO.getStdout
  for line in (← IO.FS.lines path) do
    if line.trimAscii.isEmpty then continue
    match Json.parse line >>= answer with
    | .ok a => out.putStrLn a.compress
    | .error e =>
      IO.eprintln s!"bad query: {e}\n  {line}"
      return 1
  return 0
