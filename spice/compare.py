import math, struct, sys, wave

def load(path, peak):
    with wave.open(path) as w:
        n = w.getnframes()
        raw = struct.unpack(f"<{n}h", w.readframes(n))
    return [peak * s / 32000 for s in raw]

SR = 48000
ref = load(sys.argv[1], float(sys.argv[2]))
dut = load(sys.argv[3], float(sys.argv[4]))
n = min(len(ref), len(dut))

def crossings(y, start):
    return [i for i in range(start, n - 1) if y[i] < 0 <= y[i + 1]]

def freq_at(y, t_ms):
    c = crossings(y, int(t_ms * SR / 1000))
    return SR / (c[1] - c[0])

print("  t ms   ngspice Hz   rust Hz")
for t in (5, 10, 20, 40, 100, 200):
    print(f"{t:6} {freq_at(ref, t):12.1f} {freq_at(dut, t):9.1f}")

print("window ms   ngspice rms   rust rms")
for a, b in ((1, 4), (4, 10), (10, 30), (30, 100), (100, 300), (300, 590)):
    rms = lambda y: math.sqrt(sum(v * v for v in y[a * 48:b * 48]) / ((b - a) * 48))
    print(f"{a:4}-{b:<4} {rms(ref):13.3f} {rms(dut):10.3f}")

seg = slice(48, 48 * 100)
r, d = ref[seg], dut[seg]
corr = sum(x * y for x, y in zip(r, d)) / math.sqrt(sum(x * x for x in r) * sum(y * y for y in d))
print(f"correlation 1-100 ms: {corr:.4f}")
