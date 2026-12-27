"""Offline data builder. No Python, corpora or training code is required by Sloga.

Build inputs: pymorphy3 2.0.6, pymorphy3-dicts-ru 2.4.417150.4580142,
NumPy, UD r2.16 train splits from UD_Russian-GSD and UD_English-EWT.
Pass the two CoNLL-U paths (Russian, English). No personal data is used.
"""
from collections import Counter, defaultdict
from pathlib import Path
import struct
import sys
import numpy as np
import pymorphy3

HERE = Path(__file__).parent
RU, EN = [Path(p) for p in sys.argv[1:3]]
WORDS = [word for lang in ('ru', 'en') for word in (HERE / (lang + '.txt')).read_text(encoding='utf8').splitlines()]
INDEX = {w:i for i,w in enumerate(WORDS)}
TAGS = 48
CASES = ('nomn', 'gent', 'datv', 'accs', 'ablt', 'loct')
GENDERS = {'masc':1, 'femn':2, 'neut':3}

def corpus(path):
    sent = []
    with path.open(encoding='utf8') as stream:
        for line in stream:
            if not line.strip():
                if sent:
                    yield sent
                    sent = []
            elif not line.startswith('#'):
                parts = line.rstrip().split('\t')
                if parts[0].isdigit():
                    sent.append(parts[1:5])
    if sent:
        yield sent

def ru_tag(t):
    if t.POS == 'INFN':
        return 1
    if t.POS == 'VERB':
        if t.tense == 'past':
            return 5 if t.number=='plur' else 1 + GENDERS.get(t.gender, 1)
        if t.person:
            return 6 + ('1per','2per','3per').index(t.person) + 3 * (t.number=='plur')
        return 12
    if t.POS == 'NOUN' and t.case in CASES:
        return 13 + CASES.index(t.case) + 6 * (t.number=='plur')
    if t.POS == 'ADJF':
        if t.case == 'nomn':
            return 28 if t.number=='plur' else 24 + GENDERS.get(t.gender, 1)
        return 29
    return {'ADJS':30,'ADVB':31,'PREP':32,'CONJ':33,'NPRO':34,'PRCL':35}.get(t.POS,36)

def ru_forms(word, morph):
    parses = [p for p in morph.parse(word) if p.is_known]
    if not parses:
        return (0,0,0,0,word)
    p = parses[0]
    # Some past plurals are also imperatives, e.g. пришли.
    if p.tag.POS == 'VERB' and p.tag.mood == 'impr':
        p = next((v for v in parses if v.tag.tense=='past' and v.tag.number=='plur'),p)
    case_mask = 0
    ambiguous = 0
    for v in parses:
        if v.tag.POS != p.tag.POS or v.normal_form != p.normal_form:
            if v.score >= .15:
                ambiguous=1
            continue
        if v.tag.case in CASES:
            case_mask |= 1 << CASES.index(v.tag.case)
    special = any(f in p.tag for f in ('Name','Surn','Patr','Geox','Abbr','Orgn'))
    return (ru_tag(p.tag),GENDERS.get(p.tag.gender,0),case_mask,ambiguous+2*special,p.normal_form)

def en_forms():
    table=defaultdict(Counter)
    penn={'VB':37,'VBP':37,'VBZ':38,'VBD':39,'VBN':40,'VBG':41,'NN':42,'NNS':43,'JJ':44,'RB':45,'PRP':46,'MD':47}
    for sent in corpus(EN):
        for word,lemma,pos,tag in sent:
            table[word.lower()][(penn.get(tag,36),lemma.lower())]+=1
    for word,c in table.items():
        (tag,lemma),n=c.most_common(1)[0]
        yield word,(tag,0,0,int(n/sum(c.values())<.78),lemma)

def build_forms():
    morph=pymorphy3.MorphAnalyzer()
    english=dict(en_forms())
    forms=[]
    groups=defaultdict(list)
    for i,w in enumerate(WORDS):
        tag,gender,mask,flags,lemma=english.get(w,(0,0,0,0,w)) if w.isascii() else ru_forms(w,morph)
        forms.append([tag,gender,mask,flags,0])
        family=1 if 1<=tag<=12 else 2 if 13<=tag<=24 else 3 if 25<=tag<=29 else 4 if 37<=tag<=41 else 0
        if family:
            groups[family,lemma].append(i)
    for ids in groups.values():
        if len(ids)>1:
            for i,j in zip(ids,ids[1:]+ids[:1]):
                forms[i][-1]=j+1
    with (HERE/'forms.bin').open('wb') as f:
        for row in forms:
            f.write(struct.pack('<BBBBI',*row))
    print("Forms:",sum(row[0]!=0 for row in forms),"groups:",len(groups),flush=True)

if '--reuse' not in sys.argv:
    build_forms()

# Two compact contextual networks. Each takes a sum of six learned embeddings
# (word frequency IDs and morphological tags at three positions), then tanh.
# No documents, tokens or user history are stored in the quantized weights.
T = (HERE/'forms.bin').read_bytes()[::8]
FREQUENT=1536
EN_OFFSET=WORDS.index('the')
STRIDE=FREQUENT*2+3+TAGS
HIDDEN=32
rng=np.random.default_rng(42)

def describe(w):
    if not w:
        return (0,0)
    i=INDEX.get(w)
    if i is None:
        return (1,0)
    en=i>=EN_OFFSET
    rank=i-EN_OFFSET if en else i
    return (3+rank+int(en)*FREQUENT if rank<FREQUENT else 1+int(en), T[i])

def samples():
    for path in (RU,EN):
        for n,sent in enumerate(corpus(path)):
            words=[]
            comma=False
            for word,_,pos,_ in sent:
                if pos=='PUNCT':
                    comma|=word==','
                else:
                    words.append((word.lower(),int(comma)))
                    comma=False
            yield words,n%12==0
    # Balance the sparse conversational person and gender forms with generated
    # pronoun / verb pairs. Pairing is based on the dictionary, not test phrases.
    left={1:'хочу нужно хочу могу будет можем будем надо можно хочу буду буду должен должны',
          2:'он',3:'она',4:'оно',5:'они мы вы',6:'я',7:'ты',8:'он она',9:'мы',
          10:'вы',11:'они',37:'i we they you can will to',38:'he she it'}
    for begin,end in ((0,36000),(EN_OFFSET,EN_OFFSET+14000)):
        for i in range(begin,end):
            tag=T[i]
            if tag not in left:
                continue
            for _ in range(2):
                p=rng.choice(left[tag].split())
                sequence=[p,WORDS[i]]
                if tag in (2,3,4,5,6,7,8,9,10,11) and rng.random()<.33:
                    sequence.insert(1,rng.choice(['уже','не','вчера','сегодня','тоже']))
                yield [(word,0) for word in sequence],False

def dataset():
    all_rows=[]
    for words,valid in samples():
        ids=[(0,0),(0,0)]+[describe(w) for w,_ in words]+[(0,0)]
        for j,(_,comma) in enumerate(words):
            prev2,prev,word,future=ids[j:j+4]
            if not valid and rng.random()<.16:
                future=(0,0)
            all_rows.append((*prev2,*prev,*word,*future,comma,valid))
    return np.array(all_rows,dtype=np.int32)

def pack(f,arr):
    scale=np.abs(arr).max()/127.
    f.write(struct.pack('<f',scale))
    f.write(np.rint(arr/scale).astype(np.int8).tobytes())

def train(rows,punctuation):
    if not punctuation:
        rows=rows[rows[:,5]>0]
    target=rows[:,8 if punctuation else 5]
    features=rows[:,[2,3,4,5,6,7] if punctuation else [0,1,2,3,6,7]].copy()
    features[:,1::2]+=STRIDE-TAGS
    features+=np.repeat(np.arange(3)*STRIDE,2)
    val=rows[:,9].astype(bool)
    train_idx=np.flatnonzero(~val)
    outputs=2 if punctuation else TAGS
    emb=rng.normal(0,.07,(STRIDE*3,HIDDEN)).astype(np.float32)
    out=rng.normal(0,.08,(HIDDEN,outputs)).astype(np.float32)
    grad=np.zeros_like(emb)
    g2=np.full_like(emb,.001)
    o2=np.full_like(out,.001)
    def forward(x):
        hidden=np.tanh(emb[x].sum(axis=1))
        logits=hidden@out
        exp=np.exp(logits-logits.max(axis=1,keepdims=True))
        return hidden,exp/exp.sum(axis=1,keepdims=True)
    for epoch in range(9):
        rng.shuffle(train_idx)
        for i in range(0,len(train_idx),768):
            indices=train_idx[i:i+768]
            x=features[indices]
            h,d=forward(x)
            d[np.arange(len(x)),target[indices]]-=1
            de=(d@out.T)*(1-h*h)
            do=h.T@d
            grad.fill(0)
            for slot in x.T:
                np.add.at(grad,slot,de)
            g2+=grad*grad
            o2+=do*do
            emb-=.105*grad/np.sqrt(g2)
            out-=.105*do/np.sqrt(o2)
    _,p=forward(features[val])
    print('Comma' if punctuation else 'Masked tag',len(train_idx),'validation',len(p),'accuracy',round((p.argmax(1)==target[val]).mean(),4),flush=True)
    with (HERE/('comma.bin' if punctuation else 'context.bin')).open('wb') as f:
        pack(f,emb)
        pack(f,out.T)

data=dataset()
train(data,False)
train(data,True)

