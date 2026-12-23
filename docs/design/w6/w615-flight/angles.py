"""cos and sin of the audit's 24 angles (pi k / 24) and of the gate's 0.3 rad, written as bits (hex floats) so that no
run calls libm (macOS values: the lines of audit1728.py and gate_model.py on the laptop, bit for bit)."""
H = float.fromhex
AUDIT = [(H(c), H(s)) for c, s in (
    ("0x1.0000000000000p+0", "0x0.0p+0"),
    ("0x1.fb9ea92ec689bp-1", "0x1.0b5150f6da2d0p-3"),
    ("0x1.ee8dd4748bf15p-1", "0x1.0907dc1930690p-2"),
    ("0x1.d906bcf328d46p-1", "0x1.87de2a6aea963p-2"),
    ("0x1.bb67ae8584cabp-1", "0x1.fffffffffffffp-2"),
    ("0x1.963268b572492p-1", "0x1.37af93f9513eap-1"),
    ("0x1.6a09e667f3bcdp-1", "0x1.6a09e667f3bccp-1"),
    ("0x1.37af93f9513eap-1", "0x1.963268b572492p-1"),
    ("0x1.0000000000001p-1", "0x1.bb67ae8584caap-1"),
    ("0x1.87de2a6aea964p-2", "0x1.d906bcf328d46p-1"),
    ("0x1.0907dc1930690p-2", "0x1.ee8dd4748bf15p-1"),
    ("0x1.0b5150f6da2d5p-3", "0x1.fb9ea92ec689bp-1"),
    ("0x1.1a62633145c07p-54", "0x1.0000000000000p+0"),
    ("-0x1.0b5150f6da2d1p-3", "0x1.fb9ea92ec689bp-1"),
    ("-0x1.0907dc193068ep-2", "0x1.ee8dd4748bf15p-1"),
    ("-0x1.87de2a6aea95ep-2", "0x1.d906bcf328d47p-1"),
    ("-0x1.ffffffffffffdp-2", "0x1.bb67ae8584cabp-1"),
    ("-0x1.37af93f9513eap-1", "0x1.963268b572492p-1"),
    ("-0x1.6a09e667f3bccp-1", "0x1.6a09e667f3bcdp-1"),
    ("-0x1.963268b572491p-1", "0x1.37af93f9513ecp-1"),
    ("-0x1.bb67ae8584cabp-1", "0x1.fffffffffffffp-2"),
    ("-0x1.d906bcf328d46p-1", "0x1.87de2a6aea965p-2"),
    ("-0x1.ee8dd4748bf14p-1", "0x1.0907dc1930695p-2"),
    ("-0x1.fb9ea92ec689bp-1", "0x1.0b5150f6da2dfp-3"),
)]
GATE = (H("0x1.e921dd42f09bap-1"), H("0x1.2e9cd95baba33p-2"))
