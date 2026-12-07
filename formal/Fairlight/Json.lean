import Lean.Data.Json
import Fairlight.Want
import Fairlight.Check

/-!
# The oracle's encoding

How `Oracle.lean` reads and writes the model's terms, which
`crates/fairlightui-formal-tests` writes and reads the same way:

- a unit is its suffix, `"px"`, or `"none"` for none;
- a type is `"str"`, `"bool"`, `"colour"`, `"finish"`, `"range"`, `"word"`,
  `"indexed"`, `"material"` or `"unknown"`, or one of `{"num": unit or null}`,
  `{"list": T}`, `{"tuple": [T, ...]}`, `{"record": [[name, T], ...]}`, `{"ident": name}`,
  `{"tagged": [name, [T, ...]]}`, `{"lit": text}` and `{"either": [T, ...]}`;
- a value is `"bool"`, `"colour"`, `"finish"`, `"material"`, `"range"` or
  `"nil"`, or one of `{"num": unit}`, `{"str": text}`, `{"list": [V, ...]}`,
  `{"record": [[name, V], ...]}`, `{"name": name}`, `{"indexed": name}` and
  `{"call": [name, [V, ...]]}`;
- a want is its name in lower case, or `{"oneOf": [name, ...]}`;
- an expression is `"int"`, `"bool"` or `"hex"`, or one of `{"num": unit}`,
  `{"str": text}`, `{"var": name}`, `{"list": [E, ...]}`,
  `{"record": [[name, E], ...]}`, `{"field": [E, name]}`, `{"index": [E, E]}`,
  `{"range": [E, E]}`, `{"tag": [name, [E, ...]]}`, `{"call": [name, [E, ...]]}`,
  `{"unary": [op, E]}`,
  `{"binary": [op, E, E]}`, `{"cond": [E, E, E]}`, `{"entry": [root, name]}`,
  `{"slotAt": E}` and `{"text": [E, ...]}`. A tag names no function, and a
  call names one.
-/

namespace Fairlight

open Lean (Json)

def Unit.name : Unit → String
  | .none => "none" | .px => "px" | .pct => "pct" | .db => "db"
  | .deg => "deg" | .rad => "rad" | .ms => "ms" | .s => "s"

def Unit.all : List Unit := [.none, .px, .pct, .db, .deg, .rad, .ms, .s]

def Unit.fromJson (j : Json) : Except String Unit := do
  let s ← j.getStr?
  match Unit.all.find? (·.name == s) with
  | .some u => pure u
  | .none => throw s!"no unit `{s}`"

/-- The one key of an object, and what it holds. -/
def single (j : Json) : Except String (String × Json) := do
  match (← j.getObj?).toArray with
  | #[⟨k, v⟩] => pure (k, v)
  | _ => throw s!"expected an object of one key: {j.compress}"

def triple (j : Json) : Except String (Json × Json × Json) := do
  match ← j.getArr? with
  | #[a, b, c] => pure (a, b, c)
  | _ => throw s!"expected a triple: {j.compress}"

def pair (j : Json) : Except String (Json × Json) := do
  match ← j.getArr? with
  | #[a, b] => pure (a, b)
  | _ => throw s!"expected a pair: {j.compress}"

mutual

partial def Ty.fromJson (j : Json) : Except String Ty := do
  if let .ok s := j.getStr? then
    return ← match s with
      | "str" => pure .str | "bool" => pure .bool | "colour" => pure .colour
      | "finish" => pure .finish | "range" => pure .range | "word" => pure .word
      | "indexed" => pure .indexed | "material" => pure .material | "unknown" => pure .unknown
      | "int" => pure .int
      | s => throw s!"no type `{s}`"
  let (k, v) ← single j
  match k with
  | "num" => if v.isNull then pure (.num .unknown) else return .num (.known (← Unit.fromJson v))
  | "list" => return .list (← Ty.fromJson v)
  | "tuple" => return .tuple (← Tys.fromJson v)
  | "record" => return .record (← Fields.fromJson v)
  | "ident" => return .ident (← v.getStr?)
  | "tagged" => do
    let (n, args) ← pair v
    return .tagged (← n.getStr?) (← Tys.fromJson args)
  | "lit" => return .lit (← v.getStr?)
  | "either" => return .either (← Tys.fromJson v)
  | k => throw s!"no type `{k}`"

partial def Tys.fromJson (j : Json) : Except String Tys := do
  return Tys.ofList (← (← j.getArr?).toList.mapM Ty.fromJson)

partial def Fields.fromJson (j : Json) : Except String Fields := do
  let fs ← (← j.getArr?).toList.mapM fun f => do
    let (k, t) ← pair f
    return ((← k.getStr?), (← Ty.fromJson t))
  return Fields.ofList fs

end

mutual

partial def Ty.toJson : Ty → Json
  | .num .unknown => Json.mkObj [("num", Json.null)]
  | .num (.known u) => Json.mkObj [("num", u.name)]
  | .str => "str" | .bool => "bool" | .colour => "colour" | .finish => "finish"
  | .range => "range" | .word => "word" | .indexed => "indexed"
  | .material => "material" | .unknown => "unknown" | .int => "int"
  | .list t => Json.mkObj [("list", t.toJson)]
  | .tuple ts => Json.mkObj [("tuple", Tys.toJson ts)]
  | .record fs => Json.mkObj [("record", Fields.toJson fs)]
  | .ident n => Json.mkObj [("ident", n)]
  | .tagged n args => Json.mkObj [("tagged", Json.arr #[n, Tys.toJson args])]
  | .lit text => Json.mkObj [("lit", text)]
  | .either ts => Json.mkObj [("either", Tys.toJson ts)]

partial def Tys.toJson (ts : Tys) : Json :=
  let rec go : Tys → List Json
    | .nil => []
    | .cons t ts => t.toJson :: go ts
  Json.arr (go ts).toArray

partial def Fields.toJson (fs : Fields) : Json :=
  let rec go : Fields → List Json
    | .nil => []
    | .cons k t fs => Json.arr #[k, t.toJson] :: go fs
  Json.arr (go fs).toArray

end

partial def Value.fromJson (j : Json) : Except String Value := do
  if let .ok s := j.getStr? then
    return ← match s with
      | "bool" => pure .bool | "colour" => pure .colour | "finish" => pure .finish
      | "material" => pure .material | "range" => pure .range | "nil" => pure .nil
      | "int" => pure .int
      | s => throw s!"no value `{s}`"
  let (k, v) ← single j
  match k with
  | "num" => return .num (← Unit.fromJson v)
  | "str" => return .str (← v.getStr?)
  | "list" => return .list (← (← v.getArr?).toList.mapM Value.fromJson)
  | "tuple" => return .tuple (← (← v.getArr?).toList.mapM Value.fromJson)
  | "record" => do
    let fs ← (← v.getArr?).toList.mapM fun f => do
      let (k, x) ← pair f
      return ((← k.getStr?), (← Value.fromJson x))
    return .record fs
  | "name" => return .name (← v.getStr?)
  | "indexed" => return .indexed (← v.getStr?)
  | "call" => do
    let (n, args) ← pair v
    return .call (← n.getStr?) (← (← args.getArr?).toList.mapM Value.fromJson)
  | k => throw s!"no value `{k}`"

partial def Value.toJson : Value → Json
  | .num u => Json.mkObj [("num", u.name)]
  | .int => "int"
  | .str s => Json.mkObj [("str", s)]
  | .bool => "bool" | .colour => "colour" | .finish => "finish"
  | .material => "material" | .range => "range" | .nil => "nil"
  | .list xs => Json.mkObj [("list", Json.arr (xs.map Value.toJson).toArray)]
  | .tuple xs => Json.mkObj [("tuple", Json.arr (xs.map Value.toJson).toArray)]
  | .record fs => Json.mkObj [("record", Json.arr (fs.map fun (k, x) => Json.arr #[k, x.toJson]).toArray)]
  | .name n => Json.mkObj [("name", n)]
  | .indexed n => Json.mkObj [("indexed", n)]
  | .call n xs => Json.mkObj [("call", Json.arr #[n, Json.arr (xs.map Value.toJson).toArray])]

partial def Expr.fromJson (j : Json) : Except String Expr := do
  if let .ok s := j.getStr? then
    return ← match s with
      | "int" => pure .int | "bool" => pure .bool | "hex" => pure .hex
      | s => throw s!"no expression `{s}`"
  let (k, v) ← single j
  match k with
  | "num" => return .num (← Unit.fromJson v)
  | "str" => return .str (← v.getStr?)
  | "var" => return .var (← v.getStr?)
  | "list" => return .list (← (← v.getArr?).toList.mapM Expr.fromJson)
  | "tuple" => return .tuple (← (← v.getArr?).toList.mapM Expr.fromJson)
  | "record" => return .record (← (← v.getArr?).toList.mapM fun f => do
      let (k, e) ← pair f
      return ((← k.getStr?), (← Expr.fromJson e)))
  | "field" => do
    let (e, k) ← pair v
    return .field (← Expr.fromJson e) (← k.getStr?)
  | "index" => do
    let (e, i) ← pair v
    return .index (← Expr.fromJson e) (← Expr.fromJson i)
  | "range" => do
    let (a, b) ← pair v
    return .range (← Expr.fromJson a) (← Expr.fromJson b)
  | "tag" => do
    let (n, args) ← pair v
    let n ← n.getStr?
    if functions.contains n then throw s!"`{n}` is a function, which the model has not"
    return .tag n (← (← args.getArr?).toList.mapM Expr.fromJson)
  | "call" => do
    let (f, args) ← pair v
    let f ← f.getStr?
    if !functions.contains f then throw s!"`{f}` is no function"
    return .call f (← (← args.getArr?).toList.mapM Expr.fromJson)
  | "unary" => do
    let (op, e) ← pair v
    return .unary (← op.getStr?) (← Expr.fromJson e)
  | "binary" => do
    let (op, a, b) ← triple v
    return .binary (← op.getStr?) (← Expr.fromJson a) (← Expr.fromJson b)
  | "cond" => do
    let (c, a, b) ← triple v
    return .cond (← Expr.fromJson c) (← Expr.fromJson a) (← Expr.fromJson b)
  | "entry" => do
    let (root, k) ← pair v
    return .entry (← root.getStr?) (← k.getStr?)
  | "slotAt" => return .slotAt (← Expr.fromJson v)
  | "text" => return .text (← (← v.getArr?).toList.mapM Expr.fromJson)
  | k => throw s!"no expression `{k}`"

def Want.fromJson (j : Json) : Except String Want := do
  if let .ok s := j.getStr? then
    return ← match s with
      | "ratio" => pure .ratio | "int" => pure .int | "length" => pure .length | "dim" => pure .dim
      | "angle" => pure .angle | "duration" => pure .duration | "str" => pure .str
      | "bool" => pure .bool | "list" => pure .list | "ident" => pure .ident
      | "pair" => pure .pair | "edges" => pure .edges | "corners" => pure .corners
      | "motion" => pure .motion | "profile" => pure .profile | "finish" => pure .finish
      | "material" => pure .material | "colour" => pure .colour | "albedo" => pure .albedo
      | "edge" => pure .edge | "travel" => pure .travel | "extent" => pure .extent
      | "outline" => pure .outline | "carve" => pure .carve
      | s => throw s!"no want `{s}`"
  let (k, v) ← single j
  match k with
  | "oneOf" => return .oneOf (← (← v.getArr?).toList.mapM (·.getStr?))
  | k => throw s!"no want `{k}`"

end Fairlight
