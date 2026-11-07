# Generates the amp app's test fixtures: trained small recurrent models (NAM LSTM + RTNeural JSON) and reference
# outputs from independent implementations (torch nn.LSTM/nn.GRU; a numpy re-implementation of NAM WaveNet).
import json, math, sys, numpy as np, torch, torch.nn as nn
torch.manual_seed(7); np.random.seed(7)
OUT = sys.argv[1]
SR = 48000

def pluck(n, f0, rng):
    N = int(SR / f0); buf = rng.uniform(-1, 1, N); out = np.zeros(n)
    for i in range(n):
        out[i] = buf[i % N]; buf[i % N] = 0.5 * (buf[i % N] + buf[(i + 1) % N]) * 0.9985
    return out

def make_signal(n, seed):
    rng = np.random.default_rng(seed); sig = np.zeros(n); t = 0
    while t < n:
        f = 82.4 * 2 ** (rng.integers(0, 30) / 12); L = min(n - t, rng.integers(6000, 24000))
        sig[t:t + L] += pluck(L, f, rng) * rng.uniform(0.1, 0.9); t += rng.integers(3000, 12000)
    sig += 0.01 * rng.standard_normal(n)
    return np.clip(sig, -1, 1).astype(np.float32)

def reference_amp(x):
    # synthetic target: asymmetric soft clip followed by a one-pole low-pass (NOT a capture of any real device)
    y = np.tanh(4.0 * x + 0.3) - np.tanh(0.3)
    a = math.exp(-2 * math.pi * 4000 / SR); out = np.zeros_like(y); s = 0.0
    for i, v in enumerate(y): s = (1 - a) * v + a * s; out[i] = s
    return (0.8 * out).astype(np.float32)

class Net(nn.Module):
    def __init__(s, kind, H, skip):
        super().__init__(); s.kind, s.skip = kind, skip
        s.rnn = (nn.LSTM if kind == 'lstm' else nn.GRU)(1, H, batch_first=True); s.lin = nn.Linear(H, 1)
    def forward(s, x):
        h, _ = s.rnn(x); y = s.lin(h)
        return y + x if s.skip else y

def train(kind, H, skip, steps):
    x = make_signal(SR * 8, 1); y = reference_amp(x)
    X = torch.tensor(x)[None, :, None]; Y = torch.tensor(y)[None, :, None]
    net = Net(kind, H, skip); opt = torch.optim.Adam(net.parameters(), 3e-3)
    seg = 2048; nb = 16
    for step in range(steps):
        idx = np.random.randint(0, X.shape[1] - seg, nb)
        xb = torch.cat([X[:, i:i + seg] for i in idx]); yb = torch.cat([Y[:, i:i + seg] for i in idx])
        # warm the state on the first 256 samples, score the rest
        pred = net(xb); loss = ((pred[:, 256:] - yb[:, 256:]) ** 2).mean()
        opt.zero_grad(); loss.backward(); opt.step()
        if step % 100 == 0: print(kind, step, float(loss), flush=True)
    return net, float(loss)

def esr(pred, ref): return float(((pred - ref) ** 2).sum() / (ref ** 2).sum())

# ---- the shared test input: 2048 samples of plucks (never seen in training: other seed)
xin = make_signal(2048 + 4096, 99)[:2048]
json.dump([round(float(v), 7) for v in xin], open(f'{OUT}/ref_input.json', 'w'))
res = {}

def run_torch(net, x):
    with torch.no_grad(): return net(torch.tensor(x)[None, :, None])[0, :, 0].numpy()

# ---- LSTM 16 (NAM + RTNeural export)
lstm, l = train('lstm', 16, False, 900)
y = run_torch(lstm, xin); tgt = reference_amp(make_signal(2048 + 4096, 99))[:2048]
print('lstm ESR vs target', esr(y[256:], tgt[256:]))
H = 16; W = torch.cat([lstm.rnn.weight_ih_l0, lstm.rnn.weight_hh_l0], 1).detach().numpy(); b = (lstm.rnn.bias_ih_l0 + lstm.rnn.bias_hh_l0).detach().numpy()
weights = list(W.flatten()) + list(b) + [0.0] * H + [0.0] * H + list(lstm.lin.weight.detach().numpy().flatten()) + [float(lstm.lin.bias)]
nam = {"version": "0.5.4", "metadata": {"name": "Reference soft-clip LSTM (synthetic target)", "loudness": -18.0, "gear_type": "amp", "tone_type": "crunch",
        "notes": "Trained by the Portamax project on a synthetic reference nonlinearity (asymmetric tanh plus a 4 kHz one-pole), not on any real amplifier."},
       "architecture": "LSTM", "config": {"input_size": 1, "hidden_size": H, "num_layers": 1}, "weights": [float(v) for v in weights], "sample_rate": 48000}
json.dump(nam, open(f'{OUT}/ref_softclip_lstm16.nam', 'w'))
rt = {"in_shape": [None, None, 1], "layers": [
        {"type": "lstm", "activation": "", "shape": [None, None, H], "weights": [lstm.rnn.weight_ih_l0.detach().numpy().T.tolist(), lstm.rnn.weight_hh_l0.detach().numpy().T.tolist(), b.tolist()]},
        {"type": "dense", "activation": "", "shape": [None, None, 1], "weights": [lstm.lin.weight.detach().numpy().T.tolist(), lstm.lin.bias.detach().numpy().tolist()]}],
      "model_data": {"model": "SimpleRNN", "input_size": 1, "output_size": 1, "skip": 0, "bias_fl": True, "samplerate": 48000}}
json.dump(rt, open(f'{OUT}/ref_softclip_lstm16.json', 'w'))
res['lstm16'] = [round(float(v), 7) for v in y]

# ---- GRU 8 with an input skip (RTNeural JSON, Keras gate order z,r,h and two bias rows)
gru, l = train('gru', 8, True, 700)
y = run_torch(gru, xin); print('gru ESR vs target', esr(y[256:], tgt[256:]))
H = 8
def reorder(m):  # torch rows are r,z,n -> Keras columns z,r,h
    r, z, n = m[:H], m[H:2 * H], m[2 * H:]
    return np.concatenate([z, r, n], 0)
Wk = reorder(gru.rnn.weight_ih_l0.detach().numpy()).T; Uk = reorder(gru.rnn.weight_hh_l0.detach().numpy()).T
bk = np.stack([reorder(gru.rnn.bias_ih_l0.detach().numpy()[:, None])[:, 0], reorder(gru.rnn.bias_hh_l0.detach().numpy()[:, None])[:, 0]])
rt = {"in_shape": [None, None, 1], "layers": [
        {"type": "gru", "activation": "", "shape": [None, None, H], "weights": [Wk.tolist(), Uk.tolist(), bk.tolist()]},
        {"type": "dense", "activation": "", "shape": [None, None, 1], "weights": [gru.lin.weight.detach().numpy().T.tolist(), gru.lin.bias.detach().numpy().tolist()]}],
      "model_data": {"model": "SimpleRNN", "input_size": 1, "output_size": 1, "skip": 1, "bias_fl": True, "samplerate": 48000}}
json.dump(rt, open(f'{OUT}/ref_softclip_gru8_skip.json', 'w'))
res['gru8_skip'] = [round(float(v), 7) for v in y]

# ---- NAM WaveNet reference (numpy, batch, float64) for the example models
def wavenet_ref(d, x, fast=False):
    w = np.array(d['weights'], dtype=np.float64); it = [0]
    def take(n): v = w[it[0]:it[0] + n]; it[0] += n; return v
    cfg = d['config']; T = len(x); xx = x.astype(np.float64)[None, :]
    layer_in = xx; head = None
    def act(a, z):
        t = a['type'] if isinstance(a, dict) else a
        if t == 'Tanh': return np.tanh(z)
        if t == 'ReLU': return np.maximum(z, 0)
        if t == 'Sigmoid': return 1 / (1 + np.exp(-z))
        if t == 'Hardtanh': return np.clip(z, -1, 1)
        if t == 'Softsign': return z / (1 + np.abs(z))
        raise ValueError(t)
    for la in cfg['layers']:
        ch, ins, cond, hs, K = la['channels'], la['input_size'], la['condition_size'], la['head_size'], la['kernel_size']
        gated = la.get('gated', False); zc = 2 * ch if gated else ch
        R = take(ch * ins).reshape(ch, ins); r = R @ layer_in
        head_acc = np.zeros((ch, T)) if head is None else head
        for dil in la['dilations']:
            Wc = take(zc * ch * K).reshape(zc, ch, K); bc = take(zc)
            Wm = take(zc * cond).reshape(zc, cond); W1 = take(ch * ch).reshape(ch, ch); b1 = take(ch)
            z = bc[:, None] + Wm @ xx
            for k in range(K):
                off = (K - 1 - k) * dil
                sh = np.pad(r, ((0, 0), (off, 0)))[:, :T]
                z = z + Wc[:, :, k] @ sh
            if gated: za = act(la['activation'], z[:ch]) * (1 / (1 + np.exp(-z[ch:])))
            else: za = act(la['activation'], z)
            head_acc = head_acc + za
            r = r + W1 @ za + b1[:, None]
        Wh = take(hs * ch).reshape(hs, ch); head_out = Wh @ head_acc
        if la.get('head_bias'): head_out = head_out + take(hs)[:, None]
        head = head_out; layer_in = r
    hscale = take(1)[0]
    assert it[0] == len(w), (it[0], len(w))
    return (head[0] * hscale)

def rf_of(d):
    return 1 + sum((la['kernel_size'] - 1) * sum(la['dilations']) for la in d['config']['layers'])

SRC = sys.argv[2]
for name in ['wavenet', 'wavenet_a1_standard']:
    d = json.load(open(f'{SRC}/{name}.nam')); rf = rf_of(d)
    xp = np.concatenate([np.zeros(rf), xin.astype(np.float64)])   # the zero prewarm every NAM host runs at load
    y = wavenet_ref(d, xp)[rf:]
    res[name] = [round(float(v), 7) for v in y]; print(name, 'rf', rf, 'rms', float(np.sqrt((y ** 2).mean())))
d = json.load(open(f'{SRC}/lstm.nam'))
# NAM example LSTM via torch cell semantics
Hh = d['config']['hidden_size']; wts = np.array(d['weights'], dtype=np.float64)
Wn = wts[:4 * Hh * (1 + Hh)].reshape(4 * Hh, 1 + Hh); bn = wts[4 * Hh * (1 + Hh):4 * Hh * (1 + Hh) + 4 * Hh]
o = 4 * Hh * (1 + Hh) + 4 * Hh; h0 = wts[o:o + Hh]; c0 = wts[o + Hh:o + 2 * Hh]; hw = wts[o + 2 * Hh:o + 3 * Hh]; hb = wts[o + 3 * Hh]
lin = nn.LSTM(1, Hh, batch_first=True).double()
with torch.no_grad():
    lin.weight_ih_l0.copy_(torch.tensor(Wn[:, :1])); lin.weight_hh_l0.copy_(torch.tensor(Wn[:, 1:])); lin.bias_ih_l0.copy_(torch.tensor(bn)); lin.bias_hh_l0.zero_()
    out, _ = lin(torch.tensor(xin.astype(np.float64))[None, :, None], (torch.tensor(h0)[None, None, :], torch.tensor(c0)[None, None, :]))
    y = (out[0] @ torch.tensor(hw)[:, None] + hb)[:, 0].numpy()
res['example_lstm'] = [round(float(v), 7) for v in y]
json.dump(res, open(f'{OUT}/ref_outputs.json', 'w'))
print('done')
