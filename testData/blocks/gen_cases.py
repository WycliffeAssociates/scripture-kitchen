# python3 testData/blocks/gen_cases.py > testData/blocks/cases.json
import json, sys

cases = []
def case(name, usfm, expect, **opts):
    c = {"name": name, "usfm": usfm}
    c.update(opts)
    c["expect"] = expect
    cases.append(c)

A = "\\id GEN\n\\h Genesis\n\\c 1\n\\p\n\\v 1 In the beginning.\n\\v 2 The earth.\n\\c 2\n\\p\n\\v 1 Thus.\n"
case("a whole book opens with its book and chapters", A,
     ["book GEN Genesis", "chapter 1", "p: ⟨1:1⟩In the beginning. ⟨1:2⟩The earth.", "chapter 2", "p: ⟨2:1⟩Thus."])
case("a verse from its paragraph's start is the paragraph", A, ["p: ⟨1:1⟩In the beginning."], ref="1:1")
case("a verse mid-paragraph continues its paragraph", A, ["p+: ⟨1:2⟩The earth."], ref="1:2")
case("a range across a chapter carries the chapter", A,
     ["p+: ⟨1:2⟩The earth.", "chapter 2", "p: ⟨2:1⟩Thus."], ref="1:2-2:1")
case("hidden verses leave their text", A,
     ["book GEN Genesis", "chapter 1", "p: In the beginning. The earth.", "chapter 2", "p: Thus."], hide=["verses"])

s = "\\id PSA\n\\c 1\n\\q1 \\v 1 one\n\\q2 two \\v 2 x\n\\q1 three\n"
case("a verse mid-line continues the poetry line open there", s, ["q2+: ⟨1:2⟩x", "q1: three"], ref="1:2")

s = "\\id PSA\n\\q2\n\\c 1\n\\v 2 x\n"
case("para styles text the tree holds in no paragraph", s, ["q2+: ⟨1:2⟩x"], **{"from": "\\v 2", "para": "\\q2"})
case("text in no paragraph is m", s, ["m: ⟨1:2⟩x"], **{"from": "\\v 2"})

s = "\\id GEN\n\\c 1\n\\s1 The Creation\n\\p\n\\v 1 a\n"
case("a section heading is a heading", s, ["book GEN GEN", "chapter 1", "# s1: The Creation", "p: ⟨1:1⟩a"])
case("a verse's tile takes its heading", s, ["# s1: The Creation", "p: ⟨1:1⟩a"], ref="1:1")
case("hidden headings are gone", s, ["p: ⟨1:1⟩a"], ref="1:1", hide=["headings"])

s = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\\f + \\fr 1:1 \\ft Or b.\\f* c\\x - \\xo 1:1 \\xt Jn 1:1\\x*.\n"
case("notes are typed, their callers read", s,
     ["p: ⟨1:1⟩a(f + [fr 1:1] [ft Or b.]) c(x - [xo 1:1] [xt Jn 1:1])."], ref="1:1")
case("hidden notes keep cross references", s,
     ["p: ⟨1:1⟩a c(x - [xo 1:1] [xt Jn 1:1])."], ref="1:1", hide=["notes"])
case("hidden cross references keep notes", s,
     ["p: ⟨1:1⟩a(f + [fr 1:1] [ft Or b.]) c."], ref="1:1", hide=["xrefs"])

s = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\\fe † \\ft end.\\fe*\n"
case("an endnote keeps its given caller", s, ["p: ⟨1:1⟩a(fe † [ft end.])"], ref="1:1")

s = "\\id MAT\n\\c 4\n\\p\n\\v 19 He said, \\wj Come.\\wj*\n"
case("character spans keep their style", s, ["p: ⟨4:19⟩He said, [wj Come.]"], ref="4:19")

s = "\\id GEN\n\\c 1\n\\p\n\\v 1 \\w In|x-strong=\"H7225\" x-morph=\"He,R\"\\w* \\w gracious|grace\\w* \\w the|lemma=\"the\" x-occurrence=\"1\"\\w*.\n"
case("words read their attributes", s,
     ["p: ⟨1:1⟩{In strong=H7225 morph=He,R} {gracious lemma=grace} {the lemma=the x-occurrence=1}."], ref="1:1")
case("hidden words are text", s, ["p: ⟨1:1⟩In gracious the."], ref="1:1", hide=["words"])

s = ("\\id MAT\n\\c 4\n\\p\n\\v 6\n"
     "\\zaln-s |x-strong=\"G25320\" x-content=\"καὶ\"\\*\n\\w and|x-occurrence=\"1\"\\w*\n\\zaln-e\\*\n"
     "\\zaln-s |x-strong=\"G52070\" x-content=\"Υἱὸς\"\\*\n\\zaln-s |x-strong=\"G15100\" x-content=\"εἶ\"\\*\n"
     "\\w you\\w*\n\\w are\\w*\n\\zaln-e\\*\n\\zaln-e\\*,\n\\w then\\w*\n")
case("an alignment groups its words, nested source words in one group", s,
     ["p: ⟨4:6⟩{and x-occurrence=1 @0} {you @1} {are @1}, {then}"], ref="4:6",
     groups=["g0 x-strong=G25320 x-content=καὶ → 0",
             "g1 x-strong=G52070 x-content=Υἱὸς + x-strong=G15100 x-content=εἶ → 1 2"])
case("hidden words have no groups", s, ["p: ⟨4:6⟩and you are, then"], ref="4:6", hide=["words"])

s = "\\id GEN\n\\c 1\n\\p\n\\v 1 Before \\fig A garden|src=\"garden.png\" size=\"span\" ref=\"1:1\" copy=\"Me\"\\fig* after.\n"
case("a figure cuts its paragraph, which continues after it", s,
     ["p: ⟨1:1⟩Before", "fig src=garden.png caption=\"A garden\" ref=1:1 alt=\"\" copy=\"Me\"", "p+: after."], ref="1:1")

s = "\\id GEN\n\\c 1\n\\fig A garden|garden.png|col|1:1|Me|Dawn in the garden|1:1\\fig*\n\\p\n\\v 1 Text.\n"
case("a USFM 2 figure reads its fields", s,
     ["book GEN GEN", "chapter 1", "fig src=garden.png caption=\"Dawn in the garden\" ref=1:1 alt=\"A garden\" copy=\"Me\"", "p: ⟨1:1⟩Text."])

s = "\\id NUM\n\\c 1\n\\p\n\\v 20 The count:\n\\tr \\th1 Tribe \\thr2 Count\n\\tr \\tc1 Judah \\tcr2 74,600\n\\tr \\tc1-2 Total\n"
case("table rows join one table, padded to its columns", s,
     ["p: ⟨1:20⟩The count:", "table 2: [*Tribe|*>Count] [Judah|>74,600] [~2Total]"], ref="1:20")

s = "\\id GEN\n\\c 1\n\\p\n\\v 1 a\n\\esb\n\\p A note on a.\n\\esbe\n"
case("a sidebar holds its own blocks", s,
     ["book GEN GEN", "chapter 1", "p: ⟨1:1⟩a", "sidebar {", "  p: A note on a.", "}"])

s = "\\id PSA\n\\cl Psalm\n\\c 1\n\\q1 \\v 1 a\n\\c 2\n\\cl Second Psalm\n\\q1 \\v 1 b\n"
case("a chapter takes its own label, else the book's and its number", s,
     ["book PSA PSA", "chapter 1 \"Psalm 1\"", "q1: ⟨1:1⟩a", "chapter 2 \"Second Psalm\"", "q1: ⟨2:1⟩b"])

s = "\\id PSA\n\\c 3\n\\d A psalm of David.\n\\q1 \\v 1 a // b\n\\b\n\\q1 c\n"
case("a psalm title is a paragraph, a // a break, a \\b a blank paragraph", s,
     ["book PSA PSA", "chapter 3", "d: A psalm of David.", "q1: ⟨3:1⟩a//b", "b: ", "q1: c"])

s = "\\id GEN\n\\imt1 Genesis\n\\is Introduction\n\\ip The book of beginnings.\n\\c 1\n\\p\n\\v 1 a\n"
case("introduction titles are headings, its paragraphs paragraphs", s,
     ["book GEN GEN", "# imt1: Genesis", "# is: Introduction", "ip: The book of beginnings.", "chapter 1", "p: ⟨1:1⟩a"])

s = "\\id GEN\n\\c 1\n\\p \\v 1 a \\v 2 b \\v 3 c\n"
case("a span ends mid-paragraph", s, ["p+: ⟨1:2⟩b"], ref="1:2")

s = "\\id MAT\n\\c 1\n\\v 1 a\n\\p b\n"
case("verse text in no paragraph keeps its own block before one", s,
     ["book MAT MAT", "chapter 1", "m: ⟨1:1⟩a", "p: b"])
s = "\\id MAT\n\\c 1\n\\v 1\n\\p b\n"
case("a bare verse in no paragraph opens the next one", s,
     ["book MAT MAT", "chapter 1", "p: ⟨1:1⟩b"])

def d(v): return json.dumps(v, ensure_ascii=False)
out = []
for c in cases:
    out.append("  {\n" + ",\n".join(f"    {d(k)}: {d(v)}" for k, v in c.items()) + "\n  }")
sys.stdout.write("[\n" + ",\n".join(out) + "\n]\n")
