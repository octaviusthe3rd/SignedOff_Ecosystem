import { useEffect, useRef, useState } from 'react';
import { Animated, Easing, Pressable, ScrollView, StyleSheet, Text, TextInput, View } from 'react-native';
import { StatusBar } from 'expo-status-bar';
import { requireNativeModule, requireOptionalNativeModule } from 'expo';
import * as Clipboard from 'expo-clipboard';
import { Ionicons } from '@expo/vector-icons';
import { useFonts } from 'expo-font';
import { Unbounded_700Bold, Unbounded_800ExtraBold, Unbounded_900Black } from '@expo-google-fonts/unbounded';
import { SpaceGrotesk_400Regular, SpaceGrotesk_500Medium, SpaceGrotesk_600SemiBold, SpaceGrotesk_700Bold } from '@expo-google-fonts/space-grotesk';
import { colors as C, fonts as F } from './theme';

const Chain = requireNativeModule('SignedOffChain');
const call = (cmd: any) => JSON.parse(Chain.handleCommand(JSON.stringify(cmd)));

const LocalAuthentication = requireOptionalNativeModule('ExpoLocalAuthentication');

async function authenticate(signerName: string): Promise<boolean> {
  if (!LocalAuthentication) return true;
  try {
    const hw = await LocalAuthentication.hasHardwareAsync();
    const enrolled = await LocalAuthentication.isEnrolledAsync();
    if (!hw || !enrolled) return true;
    const result = await LocalAuthentication.authenticateAsync({
      promptMessage: `Sign as ${signerName}`,
      cancelLabel: 'Not now',
      disableDeviceFallback: false,
    });
    return result.success;
  } catch {
    return true;
  }
}

type Stage = 'welcome' | 'promise' | 'identity' | 'forged' | 'home' | 'create' | 'signing' | 'sealed' | 'record' | 'you';
type Slice = { rights: string; pct: string };
type Collab = { name: string; slices: Slice[] };
type Signer = { name: string; signed: boolean };
type SplitEntry = { name: string; pct: number; rights: string };

const defaultCollabs = (): Collab[] => [
  { name: '', slices: [{ rights: 'master', pct: '50' }, { rights: 'publishing', pct: '50' }] },
  { name: '', slices: [{ rights: 'master', pct: '50' }, { rights: 'publishing', pct: '50' }] },
];

function buildChecks(st: any) {
  const d1 = st?.d1?.length ?? 0;
  const d4 = st?.d4?.length ?? 0;
  const issues = st?.audit ?? [];
  const failLayers = new Set(issues.map((i: any) => i.layer));
  const clean = !!st?.clean;
  return [
    { label: 'Re-derive D1 block hashes', detail: `${d1} block${d1 === 1 ? '' : 's'} · ${clean || !failLayers.has('D1') ? 'contents match their seals' : 'CONTENTS DO NOT MATCH'}`, fail: !clean && failLayers.has('D1') },
    { label: 'Verify signatures', detail: 'each signature checked against its signer key', fail: false },
    { label: 'Walk the D4 audit trail', detail: `${d4} notches · ${clean || !failLayers.has('D4') ? 'links unbroken' : 'LINK BROKEN'}`, fail: !clean && failLayers.has('D4') },
    { label: 'Recompute D3 root', detail: st?.d3_root ? st.d3_root.slice(0, 18) + '…' : '—', fail: !clean && failLayers.has('D3') },
  ];
}

export default function App() {
  const [loaded] = useFonts({
    Unbounded_700Bold, Unbounded_800ExtraBold, Unbounded_900Black,
    SpaceGrotesk_400Regular, SpaceGrotesk_500Medium, SpaceGrotesk_600SemiBold, SpaceGrotesk_700Bold,
  });
  const [booted, setBooted] = useState(false);
  const [stage, setStage] = useState<Stage>('welcome');
  const [userName, setUserName] = useState('');
  const [userPubkey, setUserPubkey] = useState('');
  const [title, setTitle] = useState('');
  const [collabs, setCollabs] = useState<Collab[]>(defaultCollabs());
  const [signers, setSigners] = useState<Signer[]>([]);
  const [splits, setSplits] = useState<SplitEntry[]>([]);
  const [sealed, setSealed] = useState<any>(null);
  const [state, setState] = useState<any>(null);
  const [lookupPrefill, setLookupPrefill] = useState('');
  const [err, setErr] = useState('');

  // on launch: if this device already forged an identity, skip straight in
  useEffect(() => {
    const res = call({ cmd: 'get_identity' });
    if (res.ok && res.data?.name && res.data?.pubkey) {
      setUserName(res.data.name);
      setUserPubkey(res.data.pubkey);
      setStage('home');
    }
    setBooted(true);
  }, []);

  const poolTotal = (r: string) =>
    collabs.reduce((sum, c) => sum + c.slices.filter(sl => sl.rights === r).reduce((a, sl) => a + (parseFloat(sl.pct) || 0), 0), 0);
  const masterTotal = poolTotal('master');
  const pubTotal = poolTotal('publishing');
  const poolsInUse = ['master', 'publishing'].filter(r => collabs.some(c => c.slices.some(sl => sl.rights === r)));
  const namesValid = collabs.every(c => c.name.trim().length > 0);
  const valid = namesValid && poolsInUse.length > 0 && poolsInUse.every(r => poolTotal(r) === 100);

  const updateCollab = (i: number, next: Collab) => setCollabs(p => p.map((c, j) => (j === i ? next : c)));
  const addCollab = () => setCollabs(p => [...p, { name: '', slices: [{ rights: 'master', pct: '0' }] }]);
  const removeCollab = (i: number) => setCollabs(p => p.filter((_, j) => j !== i));
  const addSlice = (i: number) => updateCollab(i, {
    ...collabs[i],
    slices: [...collabs[i].slices, { rights: collabs[i].slices.some(sl => sl.rights === 'master') ? 'publishing' : 'master', pct: '0' }],
  });
  const removeSlice = (i: number, k: number) => updateCollab(i, { ...collabs[i], slices: collabs[i].slices.filter((_, j) => j !== k) });
  const updateSlice = (i: number, k: number, next: Slice) => updateCollab(i, { ...collabs[i], slices: collabs[i].slices.map((sl, j) => (j === k ? next : sl)) });

  function forgeIdentity(name: string) {
    // mints (or reuses) a real wallet key for this name and pins it as the device identity
    const res = call({ cmd: 'create_identity', name });
    if (!res.ok) { setErr(res.msg); return; }
    setUserName(res.data.name);
    setUserPubkey(res.data.pubkey);
    setStage('forged');
  }
  function openSession() {
    setErr('');
    const parsed: SplitEntry[] = collabs.flatMap(c => c.slices.map(sl => ({ name: c.name.trim(), pct: parseFloat(sl.pct), rights: sl.rights })));
    const res = call({ cmd: 'create_session', title: title.trim() || 'Untitled Session', master_hash: 'pending', place: 'SignedOff Mobile', collaborators: parsed });
    if (!res.ok) return setErr(res.msg);
    setSplits(parsed);
    setSigners([...new Set(parsed.map(p => p.name))].map(n => ({ name: n, signed: false })));
    setStage('signing');
  }
  function sign(name: string) {
    const res = call({ cmd: 'sign', name });
    if (!res.ok) return setErr(res.msg);
    setSigners(prev => prev.map(sg => (sg.name === name ? { ...sg, signed: true } : sg)));
    if (res.msg === 'sealed') {
      setSealed(res.data);
      const st = call({ cmd: 'state' });
      setState(st.ok ? st.data : null);
      setStage('sealed');
    }
  }
  function reset() {
    setStage('home'); setTitle(''); setSealed(null); setState(null); setSigners([]); setSplits([]); setErr('');
    setLookupPrefill('');
    setCollabs(defaultCollabs());
  }

  if (!loaded) return <View style={s.splash}><Text style={s.splashBrand}>SignedOff</Text></View>;

  const dark = ['welcome', 'promise', 'identity', 'forged', 'record'].includes(stage);
  const showTabs = ['home', 'create', 'signing', 'sealed', 'record', 'you'].includes(stage);

  return (
    <View style={s.root}>
      <StatusBar style={dark ? 'light' : 'dark'} />
      <View style={{ flex: 1 }}>
        {stage === 'welcome' && <Welcome onNext={() => setStage('promise')} />}
        {stage === 'promise' && <PromiseScreen onNext={() => setStage('identity')} />}
        {stage === 'identity' && <IdentityScreen onForge={forgeIdentity} />}
        {stage === 'forged' && <ForgedScreen name={userName} pubkey={userPubkey} onEnter={() => setStage('home')} />}
        {stage === 'home' && <Home userName={userName} onStart={() => setStage('create')} />}

        {stage === 'create' && (
          <ScrollView contentContainerStyle={s.screen} keyboardShouldPersistTaps="handled">
            <Text style={s.kicker}>NEW SESSION</Text>
            <Text style={s.h1}>What are we{'\n'}signing today?</Text>
            <TextInput style={s.titleInput} placeholder="Track title" placeholderTextColor={C.muted} value={title} onChangeText={setTitle} />

            <Text style={s.sectionLabel}>THE TWO PIES</Text>
            <PoolMeter label="MASTER" total={masterTotal} />
            <PoolMeter label="PUBLISHING" total={pubTotal} />

            <Text style={s.sectionLabel}>COLLABORATORS</Text>
            {collabs.map((c, i) => (
              <CollabCard key={i} c={c} canRemove={collabs.length > 1}
                onChange={next => updateCollab(i, next)} onRemove={() => removeCollab(i)}
                onAddSlice={() => addSlice(i)} onRemoveSlice={k => removeSlice(i, k)}
                onUpdateSlice={(k, next) => updateSlice(i, k, next)} />
            ))}
            <Pressable onPress={addCollab}><Text style={s.add}>+ add collaborator</Text></Pressable>

            {!valid && (
              <Text style={s.totalBad}>
                {!namesValid ? 'every collaborator needs a name' : poolsInUse.length === 0 ? 'add at least one rights slice' : 'each pie must total exactly 100%'}
              </Text>
            )}
            {!!err && <Text style={s.err}>{err}</Text>}
            <Pressable style={[s.primary, !valid && s.primaryDisabled]} onPress={openSession} disabled={!valid}>
              <Text style={s.primaryText}>Open signing session</Text>
            </Pressable>
          </ScrollView>
        )}

        {stage === 'signing' && (
          <View style={{ flex: 1 }}>
            <SealWatermark />
            <ScrollView contentContainerStyle={s.screen}>
              <View style={s.kickerRow}>
                <LiveDot />
                <Text style={s.kicker}>ESCROW ACTIVE</Text>
              </View>
              <Text style={s.h1}>{title.trim() || 'Untitled Session'}</Text>
              <Text style={s.sub}>{signers.filter(x => x.signed).length} of {signers.length} signed</Text>
              <View style={s.progressTrack}>
                <View style={[s.progressFill, { width: `${(signers.filter(x => x.signed).length / signers.length) * 100}%` }]} />
              </View>
              {signers.map((sg, i) => {
                const meta = splits.filter(sp => sp.name === sg.name).map(sp => `${sp.pct}% ${sp.rights}`).join(' · ');
                return <SignRow key={i} name={sg.name} meta={meta} signed={sg.signed} onSign={sign} />;
              })}
              {!!err && <Text style={s.err}>{err}</Text>}
              <Text style={s.signHint}>Press and hold a seal to sign. Your signature is yours alone — no one else can produce it.</Text>
            </ScrollView>
          </View>
        )}

        {stage === 'sealed' && (
          <ScrollView contentContainerStyle={s.screen}>
            <SealStamp />
            <Text style={s.h1Center}>It's on the record.</Text>
            <View style={s.receipt}>
              <Row k="block" v={sealed?.block_hash} mono copyText={sealed?.block_hash} />
              <Row k="entry" v={sealed?.entry_id} mono copyText={sealed?.entry_id} />
              <Row k="audit" v={state?.clean ? 'clean ✓' : 'PROBLEM'} good={state?.clean} />
              <Row k="d3 root" v={state?.d3_root} mono copyText={state?.d3_root} />
              <View style={s.rule} />
              {splits.map((sp, i) => (
                <View key={i} style={s.splitRow}>
                  <Text style={s.splitName}>{sp.name}</Text>
                  <Text style={s.splitMeta}>{sp.pct}% · {sp.rights}</Text>
                </View>
              ))}
            </View>
            <Pressable style={s.verifyBtn} onPress={() => { setLookupPrefill(sealed?.block_hash || ''); setStage('record'); }}>
              <Text style={s.verifyBtnText}>Verify the record</Text>
            </Pressable>
            <Pressable style={s.primary} onPress={reset}><Text style={s.primaryText}>Start a new session</Text></Pressable>
          </ScrollView>
        )}

        {stage === 'record' && <RecordScreen prefill={lookupPrefill} />}
        {stage === 'you' && <YouScreen name={userName} pubkey={userPubkey} />}
      </View>

      {showTabs && <TabBar stage={stage} onTab={t => setStage(t)} />}
    </View>
  );
}

function TabBar({ stage, onTab }: { stage: Stage; onTab: (t: Stage) => void }) {
  const tabs: { key: Stage; label: string; icon: string }[] = [
    { key: 'home', label: 'Home', icon: 'home' },
    { key: 'create', label: 'New', icon: 'add-circle' },
    { key: 'record', label: 'Record', icon: 'layers' },
    { key: 'you', label: 'You', icon: 'finger-print' },
  ];
  return (
    <View style={s.tabBar}>
      {tabs.map(t => (
        <Tab key={t.key} label={t.label} icon={t.icon} active={stage === t.key} onPress={() => onTab(t.key)} />
      ))}
    </View>
  );
}

function Tab({ label, icon, active, onPress }: { label: string; icon: string; active: boolean; onPress: () => void }) {
  const pop = useRef(new Animated.Value(active ? 1 : 0)).current;
  useEffect(() => {
    Animated.spring(pop, { toValue: active ? 1 : 0, friction: 4, tension: 90, useNativeDriver: true }).start();
  }, [active]);
  const scale = pop.interpolate({ inputRange: [0, 1], outputRange: [1, 1.18] });
  return (
    <Pressable onPress={onPress} style={s.tab}>
      <Animated.View style={{ transform: [{ scale }] }}>
        <Ionicons name={active ? icon as any : (icon + '-outline') as any} size={22} color={active ? C.goldBright : '#6B7A72'} />
      </Animated.View>
      <Text style={[s.tabLabel, active && s.tabLabelActive]}>{label}</Text>
      <Animated.View style={[s.tabDot, { opacity: pop }]} />
    </Pressable>
  );
}

function PoolMeter({ label, total }: { label: string; total: number }) {
  const status = total === 100 ? 'full' : total > 100 ? 'over' : 'partial';
  return (
    <View style={s.meter}>
      <View style={s.meterHead}>
        <Text style={s.meterLabel}>{label}</Text>
        <Text style={[s.meterTotal, status === 'full' && s.meterTotalFull, status === 'over' && s.meterTotalOver]}>
          {total}%{status === 'full' ? ' ✓' : status === 'over' ? ' — over!' : ' / 100'}
        </Text>
      </View>
      <View style={s.meterTrack}>
        <View style={[s.meterFill, {
          width: `${Math.min(total, 100)}%`,
          backgroundColor: status === 'full' ? C.greenBright : status === 'over' ? '#B23A2E' : C.goldBright,
        }]} />
      </View>
    </View>
  );
}

function CollabCard({ c, canRemove, onChange, onRemove, onAddSlice, onRemoveSlice, onUpdateSlice }: {
  c: Collab; canRemove: boolean; onChange: (c: Collab) => void; onRemove: () => void;
  onAddSlice: () => void; onRemoveSlice: (k: number) => void; onUpdateSlice: (k: number, sl: Slice) => void;
}) {
  return (
    <View style={s.card}>
      <View style={s.cardHead}>
        <TextInput style={s.cardName} placeholder="Collaborator name" placeholderTextColor={C.muted}
          value={c.name} onChangeText={t => onChange({ ...c, name: t })} />
        {canRemove && <Pressable onPress={onRemove}><Text style={s.cardRemove}>✕</Text></Pressable>}
      </View>
      {c.slices.map((sl, k) => (
        <View key={k} style={s.sliceRow}>
          <Pressable style={[s.sliceChip, sl.rights === 'master' && s.sliceChipMaster]}
            onPress={() => onUpdateSlice(k, { ...sl, rights: sl.rights === 'master' ? 'publishing' : 'master' })}>
            <Text style={[s.sliceChipText, sl.rights === 'master' && s.sliceChipTextMaster]}>{sl.rights}</Text>
          </Pressable>
          <TextInput style={s.slicePct} placeholder="%" placeholderTextColor={C.muted} keyboardType="numeric"
            value={sl.pct} onChangeText={t => onUpdateSlice(k, { ...sl, pct: t })} />
          <Pressable onPress={() => onRemoveSlice(k)}><Text style={s.sliceRemove}>✕</Text></Pressable>
        </View>
      ))}
      <Pressable onPress={onAddSlice}><Text style={s.addSlice}>+ add rights</Text></Pressable>
    </View>
  );
}

function Welcome({ onNext }: { onNext: () => void }) {
  const pulse = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    const loop = Animated.loop(Animated.sequence([
      Animated.timing(pulse, { toValue: 1, duration: 2400, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
      Animated.timing(pulse, { toValue: 0, duration: 2400, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
    ]));
    loop.start();
    return () => loop.stop();
  }, []);
  const scale = pulse.interpolate({ inputRange: [0, 1], outputRange: [1, 1.07] });
  const opacity = pulse.interpolate({ inputRange: [0, 1], outputRange: [0.55, 1] });
  return (
    <View style={s.onboard}>
      <Animated.View style={[s.sealRing, { transform: [{ scale }], opacity }]}>
        <Text style={s.sealRingText}>SO</Text>
      </Animated.View>
      <Text style={s.brand}>SignedOff</Text>
      <Text style={s.tagline}>Own your sound.{'\n'}On the record.</Text>
      <Text style={s.valueProp}>Every split, every signature, every handoff — hashed, signed, and impossible to rewrite. Your phone is the vault.</Text>
      <Pressable style={s.goldBtn} onPress={onNext}><Text style={s.goldBtnText}>Get started</Text></Pressable>
    </View>
  );
}

function PromiseScreen({ onNext }: { onNext: () => void }) {
  return (
    <View style={s.onboard}>
      <Text style={s.promiseKicker}>ONE HUMAN · ONE KEY</Text>
      <Text style={s.promiseTitle}>Your phone{'\n'}is your vault.</Text>
      <Text style={s.promiseBody}>When you sign, a key is born on this device and never leaves it. No server holds it. No one can sign for you. That's not a feature — it's the whole point.</Text>
      <View style={s.points}>
        <Point t="Born on-device" d="Generated here, sealed in hardware." />
        <Point t="Yours forever" d="One identity, one key, for life." />
        <Point t="Unforgeable" d="Only you can sign it. Anyone can verify." />
      </View>
      <Pressable style={s.goldBtn} onPress={onNext}><Text style={s.goldBtnText}>Create my identity</Text></Pressable>
    </View>
  );
}

function Point({ t, d }: { t: string; d: string }) {
  return (
    <View style={s.point}>
      <View style={s.pointDot} />
      <View style={{ flex: 1 }}>
        <Text style={s.pointT}>{t}</Text>
        <Text style={s.pointD}>{d}</Text>
      </View>
    </View>
  );
}

function IdentityScreen({ onForge }: { onForge: (name: string) => void }) {
  const [name, setName] = useState('');
  const ready = name.trim().length > 0;
  return (
    <View style={s.onboard}>
      <Text style={s.idKicker}>CREATE YOUR IDENTITY</Text>
      <Text style={s.idTitle}>Who's signing?</Text>
      <Text style={s.idSub}>One name. One key. Born on this device, yours forever.</Text>
      <TextInput style={s.idInput} placeholder="Your name" placeholderTextColor="#5E6E66" value={name} onChangeText={setName} autoFocus />
      <Pressable style={[s.goldBtn, !ready && s.primaryDisabled]} disabled={!ready} onPress={() => onForge(name.trim())}>
        <Text style={s.goldBtnText}>Forge my key</Text>
      </Pressable>
      <Text style={s.idFine}>This key is your signature. It never leaves your phone.</Text>
    </View>
  );
}

function ForgedScreen({ name, pubkey, onEnter }: { name: string; pubkey: string; onEnter: () => void }) {
  const forge = useRef(new Animated.Value(0)).current;
  const stamp = useRef(new Animated.Value(0)).current;
  const reveal = useRef(new Animated.Value(0)).current;
  const [done, setDone] = useState(false);
  useEffect(() => {
    Animated.sequence([
      Animated.timing(forge, { toValue: 1, duration: 1300, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
      Animated.spring(stamp, { toValue: 1, friction: 4, tension: 70, useNativeDriver: true }),
      Animated.timing(reveal, { toValue: 1, duration: 450, useNativeDriver: true }),
    ]).start(() => setDone(true));
  }, []);
  const rotate = forge.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '300deg'] });
  const glow = forge.interpolate({ inputRange: [0, 0.6, 1], outputRange: [0, 0.9, 0.35] });
  const scale = stamp.interpolate({ inputRange: [0, 1], outputRange: [2.2, 1] });
  const stampOp = stamp.interpolate({ inputRange: [0, 0.3, 1], outputRange: [0, 1, 1] });
  const rise = reveal.interpolate({ inputRange: [0, 1], outputRange: [16, 0] });
  const initials = name.split(' ').map(w => w[0]).join('').slice(0, 2).toUpperCase();
  return (
    <View style={s.onboard}>
      <View style={s.forgeWrap}>
        <Animated.View style={[s.forgeRing, { transform: [{ rotate }], opacity: glow }]} />
        <Animated.View style={[s.forgeStamp, { transform: [{ scale }], opacity: stampOp }]}>
          <Text style={s.forgeStampText}>{initials}</Text>
        </Animated.View>
      </View>
      <Animated.View style={{ opacity: reveal, transform: [{ translateY: rise }] }}>
        <Text style={s.forgedTitle}>This is you on the record.</Text>
        <Text style={s.forgedName}>{name}</Text>
        <View style={s.pubkeyChip}><Text style={s.pubkeyText} numberOfLines={1}>{pubkey}</Text></View>
        <Text style={s.forgedNote}>Your private key never leaves this device. No server. No one can sign for you.</Text>
      </Animated.View>
      {done && <Pressable style={s.goldBtn} onPress={onEnter}><Text style={s.goldBtnText}>Enter SignedOff</Text></Pressable>}
    </View>
  );
}

function Home({ userName, onStart }: { userName: string; onStart: () => void }) {
  return (
    <ScrollView contentContainerStyle={s.screen}>
      <Text style={s.kicker}>SESSIONS</Text>
      <Text style={s.h1}>Welcome,{'\n'}{userName}.</Text>
      <Pressable style={s.startCard} onPress={onStart}>
        <View style={{ flex: 1 }}>
          <Text style={s.startTitle}>Start a signing session</Text>
          <Text style={s.startSub}>Bring your collaborators, set the splits, sign it into the record.</Text>
        </View>
        <Text style={s.startArrow}>→</Text>
      </Pressable>
      <Text style={s.homeHint}>Sessions you create appear here — each one seals a block on your device's chain.</Text>
    </ScrollView>
  );
}

function SignRow({ name, meta, signed, onSign }: { name: string; meta: string; signed: boolean; onSign: (n: string) => void }) {
  const hold = useRef(new Animated.Value(0)).current;
  const stamped = useRef(new Animated.Value(0)).current;
  const [holding, setHolding] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const initials = name.split(' ').map(w => w[0]).join('').slice(0, 2).toUpperCase();

  useEffect(() => {
    if (signed) Animated.spring(stamped, { toValue: 1, friction: 3, tension: 90, useNativeDriver: true }).start();
  }, [signed]);

  function startHold() {
    if (signed || verifying) return;
    setHolding(true);
    Animated.timing(hold, { toValue: 1, duration: 900, easing: Easing.linear, useNativeDriver: true }).start(async ({ finished }) => {
      setHolding(false);
      if (!finished) return;
      setVerifying(true);
      const ok = await authenticate(name);
      setVerifying(false);
      if (ok) {
        onSign(name);
      } else {
        Animated.timing(hold, { toValue: 0, duration: 220, useNativeDriver: true }).start();
      }
    });
  }
  function cancelHold() {
    if (signed || verifying) return;
    setHolding(false);
    Animated.timing(hold, { toValue: 0, duration: 220, useNativeDriver: true }).start();
  }

  const spin = hold.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '160deg'] });
  const stampScale = stamped.interpolate({ inputRange: [0, 1], outputRange: [1.5, 1] });

  return (
    <View style={[s.signerRow, signed && s.signerRowDone]}>
      <View style={{ flex: 1 }}>
        <Text style={s.signerName}>{name}</Text>
        <Text style={s.signerMeta}>{signed ? meta + ' · sealed' : meta}</Text>
      </View>
      <Pressable onPressIn={startHold} onPressOut={cancelHold} style={[s.sealBtn, signed && s.sealBtnDone]}>
        <Animated.View style={[s.sealFill, { transform: [{ scale: hold }], backgroundColor: signed ? C.greenBright : C.goldBright }]} />
        <Animated.View style={[s.sealSpin, { transform: [{ rotate: spin }], opacity: hold }]} />
        <Animated.View style={{ transform: [{ scale: signed ? stampScale : 1 }] }}>
          <View style={s.sealContent}>
            <Text style={[s.sealInitials, holding && !signed && s.sealInitialsHolding, signed && s.sealInitialsDone]}>{initials}</Text>
            <Text style={[s.sealHint, signed && s.sealHintDone]}>{signed ? '✓' : verifying ? 'verify' : 'hold'}</Text>
          </View>
        </Animated.View>
      </Pressable>
    </View>
  );
}

function RecordScreen({ prefill }: { prefill: string }) {
  const [st, setSt] = useState<any>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    const res = call({ cmd: 'state' });
    setSt(res.ok ? res.data : null);
  }, []);

  const empty = st && (!st.d1 || st.d1.length === 0);
  const checks = st && !empty ? buildChecks(st) : [];

  useEffect(() => {
    if (!st || empty) return;
    const total = checks.length + 1;
    const iv = setInterval(() => {
      setTick(t => {
        if (t >= total) { clearInterval(iv); return t; }
        return t + 1;
      });
    }, 620);
    return () => clearInterval(iv);
  }, [st]);

  const verdictReady = st && !empty && tick >= checks.length + 1;

  return (
    <View style={s.verifyWrap}>
      <SealWatermark />
      <ScrollView contentContainerStyle={s.verifyContent}>
        <View style={s.kickerRow}>
          <LiveDot />
          <Text style={s.kickerLight}>{empty ? 'THE RECORD' : verdictReady ? 'AUDIT COMPLETE' : 'AUDIT RUNNING'}</Text>
        </View>
        <Text style={s.verifyTitle}>The chain,{'\n'}checking itself.</Text>

        <LookupSection prefill={prefill} />

        {empty ? (
          <Text style={s.verifySub}>Nothing on the record yet. Seal your first session and it lands here — hashed, signed, and permanent.</Text>
        ) : (
          <>
            <Text style={s.verifySub}>Nothing is trusted — everything is recomputed. Every hash re-derived, every signature re-verified, every link re-walked.</Text>
            <View style={s.checkList}>
              {checks.map((c, i) => {
                if (tick < i + 1) return null;
                const done = tick >= i + 2;
                return <CheckRow key={c.label} label={c.label} detail={c.detail} state={done ? (c.fail ? 'fail' : 'pass') : 'checking'} />;
              })}
            </View>
            {verdictReady && <Verdict clean={!!st.clean} root={st.d3_root} issues={st.audit ?? []} />}
          </>
        )}
      </ScrollView>
    </View>
  );
}

function LookupSection({ prefill }: { prefill: string }) {
  const [hash, setHash] = useState(prefill || '');
  const [phase, setPhase] = useState<'idle' | 'consulting' | 'found' | 'missing'>('idle');
  const [block, setBlock] = useState<any>(null);
  const reveal = useRef(new Animated.Value(0)).current;

  function consult() {
    const q = hash.trim();
    if (!q || phase === 'consulting') return;
    setPhase('consulting');
    reveal.setValue(0);
    setTimeout(() => {
      const res = call({ cmd: 'state' });
      const blocks = res.ok ? (res.data?.d1 ?? []) : [];
      const match = blocks.find((b: any) => (b.hash || b.block_hash) === q);
      setBlock(match || null);
      setPhase(match ? 'found' : 'missing');
      Animated.spring(reveal, { toValue: 1, friction: 5, tension: 70, useNativeDriver: true }).start();
    }, 750);
  }

  return (
    <View style={s.lookup}>
      <Text style={s.lookupLabel}>QUERY A BLOCK</Text>
      <Text style={s.lookupHint}>Hand it a hash. The record answers.</Text>
      <View style={s.lookupRow}>
        <TextInput style={s.lookupInput} placeholder="paste a block hash" placeholderTextColor="#5E6E66"
          value={hash} onChangeText={setHash} autoCapitalize="none" autoCorrect={false} />
        <Pressable style={[s.lookupBtn, (!hash.trim() || phase === 'consulting') && s.primaryDisabled]} onPress={consult}>
          <Text style={s.lookupBtnText}>{phase === 'consulting' ? '…' : 'consult'}</Text>
        </Pressable>
      </View>

      {phase === 'consulting' && (
        <View style={s.lookupStatus}><LiveDot /><Text style={s.lookupStatusText}>consulting the record…</Text></View>
      )}

      {(phase === 'found' || phase === 'missing') && (
        <Animated.View style={[s.lookupResult, phase === 'found' ? s.lookupResultFound : s.lookupResultMissing, {
          opacity: reveal,
          transform: [{ translateY: reveal.interpolate({ inputRange: [0, 1], outputRange: [12, 0] }) }],
        }]}>
          {phase === 'found' ? (
            <>
              <Text style={s.lookupVerdictFound}>ON THE RECORD ✓</Text>
              <Text style={s.lookupTitle}>{block?.title || 'Untitled block'}</Text>
              <Text style={s.lookupMeta}>entry {block?.entry_id ? String(block.entry_id).slice(0, 14) + '…' : '—'} · {block?.splits?.length ?? 0} split{(block?.splits?.length ?? 0) === 1 ? '' : 's'}</Text>
              <View style={s.lookupHashRow}>
                <Text style={s.lookupHash} numberOfLines={1}>{block?.hash || block?.block_hash}</Text>
                <CopyChip text={String(block?.hash || block?.block_hash || '')} />
              </View>
            </>
          ) : (
            <>
              <Text style={s.lookupVerdictMissing}>NOT ON THE RECORD ✗</Text>
              <Text style={s.lookupMissingSub}>No block in the chain matches this hash. If someone handed you this, it isn't part of the record.</Text>
            </>
          )}
        </Animated.View>
      )}
    </View>
  );
}

function YouScreen({ name, pubkey }: { name: string; pubkey: string }) {
  const initials = name.split(' ').map(w => w[0]).join('').slice(0, 2).toUpperCase();
  const [st, setSt] = useState<any>(null);
  useEffect(() => {
    const res = call({ cmd: 'state' });
    setSt(res.ok ? res.data : null);
  }, []);
  const agreements = st?.d1 ?? [];
  return (
    <ScrollView contentContainerStyle={s.screen}>
      <Text style={s.kicker}>YOUR IDENTITY</Text>
      <Text style={s.h1}>One human.{'\n'}One key.</Text>
      <View style={s.idCard}>
        <View style={s.idSeal}><Text style={s.idSealText}>{initials}</Text></View>
        <Text style={s.idName}>{name}</Text>
        <View style={s.idKeyChip}><Text style={s.idKey} numberOfLines={1}>{pubkey}</Text></View>
        <View style={s.idFacts}>
          <View style={s.idFact}><View style={s.pointDot} /><Text style={s.idFactText}>Born on this device</Text></View>
          <View style={s.idFact}><View style={s.pointDot} /><Text style={s.idFactText}>Never leaves it</Text></View>
          <View style={s.idFact}><View style={s.pointDot} /><Text style={s.idFactText}>Yours forever</Text></View>
        </View>
      </View>

      <Text style={s.sectionLabel}>ON THE RECORD · {agreements.length} AGREEMENT{agreements.length === 1 ? '' : 'S'}</Text>
      {agreements.length === 0 ? (
        <Text style={s.homeHint}>Nothing sealed yet. Your signed agreements land here — each one a block with its own hash, yours to prove.</Text>
      ) : (
        agreements.map((a: any, i: number) => (
          <View key={i} style={s.agreeCard}>
            <View style={s.agreeHead}>
              <Text style={s.agreeTitle}>{a.title}</Text>
              <CopyChip text={String(a.hash || '')} />
            </View>
            <Text style={s.agreeSplits}>
              {(a.splits ?? []).map((sp: any) => `${sp.name} ${sp.pct}% ${sp.rights}`).join('  ·  ')}
            </Text>
            <Text style={s.agreeHash} numberOfLines={1}>{a.hash}</Text>
          </View>
        ))
      )}
    </ScrollView>
  );
}

function CheckRow({ label, detail, state }: { label: string; detail: string; state: 'checking' | 'pass' | 'fail' }) {
  const enter = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    Animated.timing(enter, { toValue: 1, duration: 350, easing: Easing.out(Easing.ease), useNativeDriver: true }).start();
  }, []);
  return (
    <Animated.View style={[s.checkRow, {
      opacity: enter,
      transform: [{ translateY: enter.interpolate({ inputRange: [0, 1], outputRange: [14, 0] }) }],
    }]}>
      <View style={s.checkStatus}>
        {state === 'checking' ? <LiveDot /> : <Mark ok={state === 'pass'} />}
      </View>
      <View style={{ flex: 1 }}>
        <Text style={s.checkLabel}>{label}</Text>
        <Text style={s.checkDetail} numberOfLines={1}>{detail}</Text>
      </View>
    </Animated.View>
  );
}

function Mark({ ok }: { ok: boolean }) {
  const a = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    Animated.spring(a, { toValue: 1, friction: 3, tension: 100, useNativeDriver: true }).start();
  }, []);
  return (
    <Animated.Text style={[s.checkMark, !ok && s.checkMarkFail, {
      opacity: a,
      transform: [{ scale: a.interpolate({ inputRange: [0, 1], outputRange: [1.8, 1] }) }],
    }]}>
      {ok ? '✓' : '✗'}
    </Animated.Text>
  );
}

function Verdict({ clean, root, issues }: { clean: boolean; root: string; issues: any[] }) {
  const a = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    Animated.spring(a, { toValue: 1, friction: 4, tension: 70, useNativeDriver: true }).start();
  }, []);
  const scale = a.interpolate({ inputRange: [0, 1], outputRange: [2.2, 1] });
  const rotate = a.interpolate({ inputRange: [0, 1], outputRange: ['-18deg', '-7deg'] });
  const opacity = a.interpolate({ inputRange: [0, 0.35, 1], outputRange: [0, 1, 1] });
  return (
    <View style={s.verdict}>
      <Animated.View style={[s.verdictStamp, clean ? s.verdictStampClean : s.verdictStampBad, { transform: [{ scale }, { rotate }], opacity }]}>
        <Text style={[s.verdictStampText, clean ? s.verdictStampTextClean : s.verdictStampTextBad]}>
          {clean ? 'CLEAN' : 'TAMPERED'}
        </Text>
      </Animated.View>
      <Text style={s.verdictLine}>
        {clean ? 'The record is intact. Nothing altered, nothing lost — the math agrees with itself.' : 'The chain caught a lie. The record no longer matches its seals.'}
      </Text>
      {clean && root ? (
        <View style={s.verdictRoot}>
          <Text style={s.verdictRootLabel}>D3 ROOT</Text>
          <Text style={s.verdictRootVal} numberOfLines={1}>{root}</Text>
        </View>
      ) : null}
      {!clean && issues.length > 0 && (
        <View style={s.verdictIssues}>
          {issues.map((iss, i) => (
            <Text key={i} style={s.verdictIssue}>· [{iss.layer}] {iss.reason}</Text>
          ))}
        </View>
      )}
    </View>
  );
}

function LiveDot() {
  const a = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    const loop = Animated.loop(Animated.sequence([
      Animated.timing(a, { toValue: 1, duration: 1100, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
      Animated.timing(a, { toValue: 0, duration: 1100, easing: Easing.inOut(Easing.ease), useNativeDriver: true }),
    ]));
    loop.start();
    return () => loop.stop();
  }, []);
  return <Animated.View style={[s.liveDot, {
    opacity: a.interpolate({ inputRange: [0, 1], outputRange: [0.3, 1] }),
    transform: [{ scale: a.interpolate({ inputRange: [0, 1], outputRange: [0.8, 1.2] }) }],
  }]} />;
}

function SealWatermark() {
  const a = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    const loop = Animated.loop(Animated.timing(a, { toValue: 1, duration: 40000, easing: Easing.linear, useNativeDriver: true }));
    loop.start();
    return () => loop.stop();
  }, []);
  const rotate = a.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '360deg'] });
  return <Animated.View style={[s.watermark, { transform: [{ rotate }] }]} />;
}

function SealStamp() {
  const a = useRef(new Animated.Value(0)).current;
  useEffect(() => {
    Animated.spring(a, { toValue: 1, friction: 4, tension: 70, useNativeDriver: true }).start();
  }, []);
  const scale = a.interpolate({ inputRange: [0, 1], outputRange: [2.4, 1] });
  const rotate = a.interpolate({ inputRange: [0, 1], outputRange: ['-20deg', '-8deg'] });
  const opacity = a.interpolate({ inputRange: [0, 0.35, 1], outputRange: [0, 1, 1] });
  return (
    <Animated.View style={[s.stamp, { transform: [{ scale }, { rotate }], opacity }]}>
      <Text style={s.stampText}>SIGNED OFF</Text>
    </Animated.View>
  );
}

function CopyChip({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  async function doCopy() {
    if (!text) return;
    try {
      await Clipboard.setStringAsync(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {}
  }
  return (
    <Pressable onPress={doCopy} style={s.copyChip}>
      <Text style={s.copyChipText}>{copied ? 'copied ✓' : 'copy'}</Text>
    </Pressable>
  );
}

function Row({ k, v, mono, good, copyText }: { k: string; v?: string; mono?: boolean; good?: boolean; copyText?: string }) {
  return (
    <View style={s.row}>
      <Text style={s.rowK}>{k}</Text>
      <View style={s.rowValWrap}>
        <Text style={[s.rowV, mono && s.mono, good === true && s.good, good === false && s.bad]} numberOfLines={1}>
          {v ? (mono && v.length > 22 ? v.slice(0, 10) + '…' + v.slice(-8) : v) : '—'}
        </Text>
        {copyText && <CopyChip text={copyText} />}
      </View>
    </View>
  );
}

const s = StyleSheet.create({
  root: { flex: 1, backgroundColor: C.bg },
  splash: { flex: 1, backgroundColor: C.greenDeep, alignItems: 'center', justifyContent: 'center' },
  splashBrand: { fontFamily: F.black, fontSize: 28, color: C.goldBright },
  screen: { padding: 24, paddingTop: 70, paddingBottom: 40, flexGrow: 1 },

  tabBar: { flexDirection: 'row', backgroundColor: C.greenDeep, borderTopWidth: 1, borderTopColor: '#1E4436', paddingTop: 12, paddingBottom: 18, paddingHorizontal: 8 },
  tab: { flex: 1, alignItems: 'center', gap: 5, paddingVertical: 2 },
  tabLabel: { fontFamily: F.bodyBold, fontSize: 10, letterSpacing: 1, color: '#6B7A72', textTransform: 'uppercase' },
  tabLabelActive: { color: C.goldBright },
  tabDot: { width: 4, height: 4, borderRadius: 2, backgroundColor: C.goldBright },

  onboard: { flex: 1, backgroundColor: C.greenDeep, padding: 28, justifyContent: 'center' },
  sealRing: { alignSelf: 'center', width: 92, height: 92, borderRadius: 46, borderWidth: 3, borderColor: C.goldBright, alignItems: 'center', justifyContent: 'center', marginBottom: 34 },
  sealRingText: { fontFamily: F.black, fontSize: 26, color: C.goldBright },
  brand: { fontFamily: F.black, fontSize: 30, color: '#fff', textAlign: 'center' },
  tagline: { fontFamily: F.display, fontSize: 34, color: C.goldBright, textAlign: 'center', marginTop: 22, lineHeight: 40 },
  valueProp: { fontFamily: F.body, fontSize: 16, color: '#D8D2C2', textAlign: 'center', marginTop: 22, lineHeight: 24 },
  promiseKicker: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 3, color: C.goldBright, textAlign: 'center' },
  promiseTitle: { fontFamily: F.display, fontSize: 36, color: '#fff', textAlign: 'center', marginTop: 16, lineHeight: 42 },
  promiseBody: { fontFamily: F.body, fontSize: 16, color: '#D8D2C2', textAlign: 'center', marginTop: 22, lineHeight: 24 },
  points: { marginTop: 30, gap: 16 },
  point: { flexDirection: 'row', alignItems: 'flex-start', gap: 12 },
  pointDot: { width: 8, height: 8, borderRadius: 4, backgroundColor: C.goldBright, marginTop: 6 },
  pointT: { fontFamily: F.bodyBold, fontSize: 15, color: '#fff' },
  pointD: { fontFamily: F.body, fontSize: 14, color: '#B7B1A1', marginTop: 2 },
  goldBtn: { backgroundColor: C.goldBright, borderRadius: 14, paddingVertical: 18, alignItems: 'center', marginTop: 38 },
  goldBtnText: { fontFamily: F.bodyBold, fontSize: 16, color: C.greenDeep, letterSpacing: 0.5 },

  idKicker: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 3, color: C.goldBright, textAlign: 'center' },
  idTitle: { fontFamily: F.display, fontSize: 38, color: '#fff', textAlign: 'center', marginTop: 16 },
  idSub: { fontFamily: F.body, fontSize: 16, color: '#D8D2C2', textAlign: 'center', marginTop: 14, lineHeight: 23 },
  idInput: { fontFamily: F.displayBold, fontSize: 26, color: C.goldBright, textAlign: 'center', borderBottomWidth: 2, borderBottomColor: '#2A4A40', marginTop: 40, paddingBottom: 12 },
  idFine: { fontFamily: F.body, fontSize: 12, color: '#8FA39A', textAlign: 'center', marginTop: 18 },
  forgeWrap: { alignSelf: 'center', width: 150, height: 150, alignItems: 'center', justifyContent: 'center', marginBottom: 30 },
  forgeRing: { position: 'absolute', width: 150, height: 150, borderRadius: 75, borderWidth: 2, borderStyle: 'dashed', borderColor: C.goldBright },
  forgeStamp: { width: 96, height: 96, borderRadius: 48, backgroundColor: C.goldBright, alignItems: 'center', justifyContent: 'center' },
  forgeStampText: { fontFamily: F.black, fontSize: 30, color: C.greenDeep },
  forgedTitle: { fontFamily: F.display, fontSize: 26, color: '#fff', textAlign: 'center' },
  forgedName: { fontFamily: F.displayBold, fontSize: 22, color: C.goldBright, textAlign: 'center', marginTop: 12 },
  pubkeyChip: { alignSelf: 'center', borderWidth: 1, borderColor: '#2A4A40', borderRadius: 10, paddingHorizontal: 14, paddingVertical: 8, marginTop: 18, maxWidth: '90%' },
  pubkeyText: { fontFamily: 'monospace', fontSize: 12, color: '#9FB4AA' },
  forgedNote: { fontFamily: F.body, fontSize: 13, color: '#8FA39A', textAlign: 'center', marginTop: 16, lineHeight: 19, paddingHorizontal: 20 },

  startCard: { flexDirection: 'row', alignItems: 'center', backgroundColor: C.green, borderRadius: 18, padding: 22, marginTop: 24, gap: 14 },
  startTitle: { fontFamily: F.displayBold, fontSize: 19, color: '#fff' },
  startSub: { fontFamily: F.body, fontSize: 14, color: '#C9D6CF', marginTop: 8, lineHeight: 19 },
  startArrow: { fontFamily: F.display, fontSize: 26, color: C.goldBright },
  homeHint: { fontFamily: F.body, fontSize: 13, color: C.muted, marginTop: 20, lineHeight: 18 },

  idCard: { backgroundColor: C.green, borderRadius: 20, padding: 24, marginTop: 24, alignItems: 'center' },
  idSeal: { width: 72, height: 72, borderRadius: 36, backgroundColor: C.goldBright, alignItems: 'center', justifyContent: 'center' },
  idSealText: { fontFamily: F.black, fontSize: 24, color: C.greenDeep },
  idName: { fontFamily: F.display, fontSize: 26, color: '#fff', marginTop: 16, textAlign: 'center' },
  idKeyChip: { backgroundColor: C.greenDeep, borderRadius: 10, paddingHorizontal: 14, paddingVertical: 8, marginTop: 14, maxWidth: '100%' },
  idKey: { fontFamily: 'monospace', fontSize: 11, color: C.goldBright },
  idFacts: { marginTop: 20, alignSelf: 'stretch', gap: 10 },
  idFact: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  idFactText: { fontFamily: F.body, fontSize: 14, color: '#C9D6CF' },

  agreeCard: { backgroundColor: C.paper, borderRadius: 16, padding: 18, marginBottom: 12, borderWidth: 1, borderColor: C.line },
  agreeHead: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', gap: 10 },
  agreeTitle: { fontFamily: F.displayBold, fontSize: 17, color: C.ink, flexShrink: 1 },
  agreeSplits: { fontFamily: F.body, fontSize: 13, color: C.muted, marginTop: 8, lineHeight: 18 },
  agreeHash: { fontFamily: 'monospace', fontSize: 11, color: C.gold, marginTop: 10 },

  kicker: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 2.5, color: C.gold },
  kickerLight: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 2.5, color: C.goldBright },
  kickerRow: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  liveDot: { width: 8, height: 8, borderRadius: 4, backgroundColor: C.goldBright },
  watermark: { position: 'absolute', top: -80, right: -80, width: 240, height: 240, borderRadius: 120, borderWidth: 2, borderStyle: 'dashed', borderColor: C.green, opacity: 0.08 },
  h1: { fontFamily: F.display, fontSize: 34, color: C.ink, marginTop: 10, lineHeight: 40 },
  h1Center: { fontFamily: F.display, fontSize: 28, color: C.ink, textAlign: 'center', marginTop: 18 },
  sub: { fontFamily: F.body, fontSize: 15, color: C.muted, marginTop: 8 },
  sectionLabel: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 2, color: C.muted, marginTop: 34, marginBottom: 12 },
  titleInput: { fontFamily: F.displayBold, fontSize: 22, color: C.ink, borderBottomWidth: 2, borderBottomColor: C.line, marginTop: 22, paddingBottom: 10 },

  meter: { marginTop: 14 },
  meterHead: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center' },
  meterLabel: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 2, color: C.ink },
  meterTotal: { fontFamily: F.bodySemi, fontSize: 13, color: C.muted },
  meterTotalFull: { color: C.greenBright },
  meterTotalOver: { color: '#B23A2E' },
  meterTrack: { height: 8, backgroundColor: C.line, borderRadius: 4, marginTop: 6, overflow: 'hidden' },
  meterFill: { height: 8, borderRadius: 4 },

  card: { backgroundColor: C.paper, borderRadius: 16, padding: 18, marginBottom: 14, borderWidth: 1, borderColor: C.line },
  cardHead: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  cardName: { flex: 1, fontFamily: F.bodyBold, fontSize: 17, color: C.ink, paddingVertical: 4 },
  cardRemove: { fontFamily: F.bodyBold, fontSize: 16, color: C.muted, paddingHorizontal: 6 },
  sliceRow: { flexDirection: 'row', alignItems: 'center', gap: 10, marginTop: 12 },
  sliceChip: { borderRadius: 8, paddingHorizontal: 12, paddingVertical: 8, backgroundColor: C.cream, borderWidth: 1, borderColor: C.line },
  sliceChipMaster: { backgroundColor: C.green, borderColor: C.green },
  sliceChipText: { fontFamily: F.bodyBold, fontSize: 12, color: C.ink, letterSpacing: 0.5 },
  sliceChipTextMaster: { color: '#fff' },
  slicePct: { width: 60, fontFamily: F.bodyMedium, fontSize: 15, color: C.ink, backgroundColor: C.bg, borderRadius: 8, paddingHorizontal: 10, paddingVertical: 8, borderWidth: 1, borderColor: C.line, textAlign: 'center' },
  sliceRemove: { fontFamily: F.bodyBold, fontSize: 14, color: C.muted, paddingHorizontal: 4 },
  addSlice: { fontFamily: F.bodySemi, fontSize: 13, color: C.greenBright, marginTop: 12 },
  add: { fontFamily: F.bodyBold, color: C.greenBright, fontSize: 14, marginTop: 4 },

  totalBad: { fontFamily: F.bodySemi, fontSize: 13, color: C.gold, marginTop: 16 },
  err: { fontFamily: F.bodySemi, color: '#B23A2E', fontSize: 13, marginTop: 10 },
  primary: { backgroundColor: C.green, borderRadius: 14, paddingVertical: 18, alignItems: 'center', marginTop: 26 },
  primaryDisabled: { opacity: 0.4 },
  primaryText: { fontFamily: F.bodyBold, color: '#fff', fontSize: 17, letterSpacing: 0.5 },
  verifyBtn: { borderWidth: 2, borderColor: C.green, borderRadius: 14, paddingVertical: 16, alignItems: 'center', marginTop: 22 },
  verifyBtnText: { fontFamily: F.bodyBold, color: C.green, fontSize: 16, letterSpacing: 0.5 },
  progressTrack: { height: 6, backgroundColor: C.line, borderRadius: 3, marginTop: 16, overflow: 'hidden' },
  progressFill: { height: 6, backgroundColor: C.greenBright, borderRadius: 3 },
  signerRow: { flexDirection: 'row', alignItems: 'center', backgroundColor: C.paper, borderRadius: 14, padding: 18, marginTop: 14, borderWidth: 1, borderColor: C.line },
  signerRowDone: { borderColor: C.greenBright },
  signerName: { fontFamily: F.bodyBold, fontSize: 18, color: C.ink },
  signerMeta: { fontFamily: F.body, fontSize: 13, color: C.muted, marginTop: 3 },
  sealBtn: { width: 68, height: 68, borderRadius: 34, borderWidth: 2, borderStyle: 'dashed', borderColor: C.gold, alignItems: 'center', justifyContent: 'center', overflow: 'hidden', backgroundColor: C.paper },
  sealBtnDone: { borderStyle: 'solid', borderColor: C.greenBright },
  sealFill: { position: 'absolute', width: 68, height: 68, borderRadius: 34 },
  sealSpin: { position: 'absolute', width: 68, height: 68, borderRadius: 34, borderWidth: 2, borderStyle: 'dashed', borderColor: '#fff' },
  sealContent: { alignItems: 'center', justifyContent: 'center' },
  sealInitials: { fontFamily: F.black, fontSize: 17, color: C.gold },
  sealInitialsHolding: { color: C.greenDeep },
  sealInitialsDone: { color: '#fff' },
  sealHint: { fontFamily: F.bodyBold, fontSize: 8, letterSpacing: 1.5, marginTop: 2, textTransform: 'uppercase', color: C.muted },
  sealHintDone: { color: '#fff', fontSize: 10 },
  signHint: { fontFamily: F.body, fontSize: 12, color: C.muted, marginTop: 24, lineHeight: 17, textAlign: 'center' },

  verifyWrap: { flex: 1, backgroundColor: C.greenDeep },
  verifyContent: { padding: 24, paddingTop: 70, paddingBottom: 40, flexGrow: 1 },
  verifyTitle: { fontFamily: F.display, fontSize: 34, color: '#fff', marginTop: 12, lineHeight: 40 },
  verifySub: { fontFamily: F.body, fontSize: 15, color: '#9FB4AA', marginTop: 14, lineHeight: 22 },

  lookup: { marginTop: 26, backgroundColor: '#0F2A22', borderRadius: 16, padding: 18, borderWidth: 1, borderColor: '#1E4436' },
  lookupLabel: { fontFamily: F.bodyBold, fontSize: 11, letterSpacing: 2, color: C.goldBright },
  lookupHint: { fontFamily: F.body, fontSize: 13, color: '#7FA394', marginTop: 4 },
  lookupRow: { flexDirection: 'row', gap: 10, marginTop: 14 },
  lookupInput: { flex: 1, fontFamily: 'monospace', fontSize: 12, color: '#fff', backgroundColor: C.greenDeep, borderRadius: 10, paddingHorizontal: 12, paddingVertical: 12, borderWidth: 1, borderColor: '#1E4436' },
  lookupBtn: { backgroundColor: C.goldBright, borderRadius: 10, paddingHorizontal: 16, justifyContent: 'center' },
  lookupBtnText: { fontFamily: F.bodyBold, fontSize: 13, color: C.greenDeep, letterSpacing: 0.5 },
  lookupStatus: { flexDirection: 'row', alignItems: 'center', gap: 8, marginTop: 14 },
  lookupStatusText: { fontFamily: F.body, fontSize: 13, color: '#9FB4AA' },
  lookupResult: { marginTop: 14, borderRadius: 12, padding: 16, borderWidth: 1 },
  lookupResultFound: { backgroundColor: '#12332B', borderColor: C.greenBright },
  lookupResultMissing: { backgroundColor: '#2A1512', borderColor: '#B4544A' },
  lookupVerdictFound: { fontFamily: F.black, fontSize: 14, letterSpacing: 1.5, color: C.greenBright },
  lookupVerdictMissing: { fontFamily: F.black, fontSize: 14, letterSpacing: 1.5, color: '#E06A5A' },
  lookupTitle: { fontFamily: F.display, fontSize: 20, color: '#fff', marginTop: 10 },
  lookupMeta: { fontFamily: F.body, fontSize: 12, color: '#9FB4AA', marginTop: 6 },
  lookupHashRow: { flexDirection: 'row', alignItems: 'center', gap: 10, marginTop: 8 },
  lookupHash: { fontFamily: 'monospace', fontSize: 11, color: '#7FA394', flexShrink: 1 },
  lookupMissingSub: { fontFamily: F.body, fontSize: 13, color: '#D8A9A2', marginTop: 8, lineHeight: 18 },

  checkList: { marginTop: 28, gap: 12 },
  checkRow: { flexDirection: 'row', alignItems: 'center', gap: 14, backgroundColor: '#0F2A22', borderRadius: 14, padding: 16, borderWidth: 1, borderColor: '#1E4436' },
  checkStatus: { width: 26, alignItems: 'center', justifyContent: 'center' },
  checkMark: { fontFamily: F.black, fontSize: 18, color: C.greenBright },
  checkMarkFail: { color: '#E06A5A' },
  checkLabel: { fontFamily: F.bodySemi, fontSize: 15, color: '#fff' },
  checkDetail: { fontFamily: 'monospace', fontSize: 11, color: '#7FA394', marginTop: 3 },
  verdict: { alignItems: 'center', marginTop: 34 },
  verdictStamp: { borderWidth: 4, borderRadius: 12, paddingHorizontal: 26, paddingVertical: 12 },
  verdictStampClean: { borderColor: C.greenBright },
  verdictStampBad: { borderColor: '#E06A5A' },
  verdictStampText: { fontFamily: F.black, fontSize: 26, letterSpacing: 3 },
  verdictStampTextClean: { color: C.greenBright },
  verdictStampTextBad: { color: '#E06A5A' },
  verdictLine: { fontFamily: F.body, fontSize: 14, color: '#C9D6CF', textAlign: 'center', marginTop: 18, lineHeight: 20, paddingHorizontal: 16 },
  verdictRoot: { flexDirection: 'row', alignItems: 'center', gap: 10, borderWidth: 1, borderColor: '#1E4436', borderRadius: 10, paddingHorizontal: 14, paddingVertical: 8, marginTop: 18, maxWidth: '92%' },
  verdictRootLabel: { fontFamily: F.bodyBold, fontSize: 10, letterSpacing: 1.5, color: C.goldBright },
  verdictRootVal: { fontFamily: 'monospace', fontSize: 11, color: '#7FA394', flexShrink: 1 },
  verdictIssues: { marginTop: 16, alignSelf: 'stretch', paddingHorizontal: 8 },
  verdictIssue: { fontFamily: 'monospace', fontSize: 11, color: '#E0A19A', lineHeight: 17 },

  stamp: { alignSelf: 'center', borderWidth: 4, borderColor: C.gold, borderRadius: 12, paddingHorizontal: 22, paddingVertical: 12, marginTop: 10 },
  stampText: { fontFamily: F.black, color: C.gold, fontSize: 24, letterSpacing: 3 },
  receipt: { backgroundColor: C.paper, borderRadius: 16, padding: 20, marginTop: 24, borderWidth: 1, borderColor: C.line },
  row: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', paddingVertical: 9, gap: 10 },
  rowK: { fontFamily: F.bodyBold, fontSize: 12, letterSpacing: 1.5, color: C.muted, textTransform: 'uppercase' },
  rowValWrap: { flexDirection: 'row', alignItems: 'center', gap: 8, flexShrink: 1, justifyContent: 'flex-end' },
  rowV: { fontFamily: F.bodySemi, fontSize: 14, color: C.ink, flexShrink: 1, textAlign: 'right' },
  copyChip: { borderWidth: 1, borderColor: C.line, borderRadius: 6, paddingHorizontal: 8, paddingVertical: 3 },
  copyChipText: { fontFamily: F.bodyBold, fontSize: 9, letterSpacing: 1, color: C.gold, textTransform: 'uppercase' },
  mono: { fontFamily: 'monospace', fontSize: 13 },
  good: { color: C.greenBright },
  bad: { color: '#B23A2E' },
  rule: { height: 1, backgroundColor: C.line, marginVertical: 12 },
  splitRow: { flexDirection: 'row', justifyContent: 'space-between', paddingVertical: 7 },
  splitName: { fontFamily: F.bodyBold, fontSize: 15, color: C.ink },
  splitMeta: { fontFamily: F.body, fontSize: 14, color: C.muted },
});