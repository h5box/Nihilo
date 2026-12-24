import re,sys
f=None;frame={};calls={}
ind=[]
for l in open(sys.argv[1]):
    if m:=re.match(r'([0-9a-f]+) <(.+)>:',l): f=m[2]; frame[f]=0; calls[f]=set(); continue
    if not f: continue
    if m:=re.search(r'addi\tsp, sp, -0x([0-9a-f]+)|addi\s+sp, sp, -0x([0-9a-f]+)',l): frame[f]+=int(m[1] or m[2],16)
    if m:=re.search(r'\b(jal|j|b\w+|call|tail)\s.*<([^+>]+)>',l):
        if m[2]!=f: calls[f].add(m[2])
    if re.search(r'\bjalr\b|\bjr\s+[^r]',l): ind.append((f,l.strip()))
memo={}
def deep(x,path=()):
    if x in path: return (10**6,['REC '+x])
    if x in memo: return memo[x]
    b=max((deep(c,path+(x,)) for c in calls.get(x,())),default=(0,[]),key=lambda t:t[0])
    memo[x]=(frame.get(x,0)+b[0],[x]+b[1]); return memo[x]
print('main',deep('prepare')); 
for h in('SysTick_Handler','ADC1_IRQHandler','USART1_IRQHandler','TIM2_IRQHandler','DMA1_Channel5_IRQHandler'): print(h,deep(h) if h in frame else None)
print(ind)
