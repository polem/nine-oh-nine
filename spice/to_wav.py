import struct, sys, wave

src, dst = sys.argv[1], sys.argv[2]
SR = 48000
SETTLE = 0.2  # bd.cir lets the circuit settle 200 ms before the hit; the WAV starts 1 ms before it

t, out, tri, env1, env3 = [], [], [], [], []
with open(src) as f:
    for line in f:
        c = line.split()
        if float(c[0]) < SETTLE:
            continue
        t.append(float(c[0]) - SETTLE); out.append(float(c[1])); tri.append(float(c[3]))
        env3.append(float(c[7])); env1.append(float(c[9]))

def resample(ys):
    res, j = [], 0
    for k in range(int(t[-1] * SR)):
        x = k / SR
        while t[j + 1] < x:
            j += 1
        a = (x - t[j]) / (t[j + 1] - t[j])
        res.append(ys[j] + a * (ys[j + 1] - ys[j]))
    return res

y = resample(out)
peak = max(abs(v) for v in y)
with wave.open(dst, "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR)
    w.writeframes(b"".join(struct.pack("<h", int(32000 * v / peak)) for v in y))

up = [t[i] for i in range(1, len(t)) if tri[i - 1] < 0 <= tri[i] and t[i] > 1e-3]
print(f"peak out {peak:.3f} V, triangle {min(tri):.2f}..{max(tri):.2f} V, env3 max {max(env3):.2f} V, env1 max {max(env1):.2f} V")
for a, b in zip(up, up[1:]):
    if a < 0.06 or abs(a - 0.1) < 0.002 or abs(a - 0.3) < 0.01:
        print(f"t={1000*(a-1e-3):6.1f} ms  f={1/(b-a):6.1f} Hz")
