"""Regular time series from a HEC-DSS 6 file (layout worked out from a file with known values)."""
import re,datetime as dt,numpy as np
STEP={'1MIN':1,'2MIN':2,'3MIN':3,'5MIN':5,'6MIN':6,'10MIN':10,'15MIN':15,'20MIN':20,'30MIN':30,'1HOUR':60,'2HOUR':120,'3HOUR':180,'6HOUR':360,'12HOUR':720,'1DAY':1440}
def read(name):
    b=open(name,'rb').read(); b=np.frombuffer(b[:len(b)//512*512],'<i4').reshape(-1,128)[:,:127].tobytes(); i4=np.frombuffer(b[:len(b)//4*4],'<i4'); a=np.frombuffer(b[:len(b)//4*4],'<f4'); out={}
    for m in np.where(i4==-9753)[0]:
        n=int(i4[m+2]); w=m+3
        if not 8<n<200 or b[4*w:4*w+1]!=b'/': continue
        path=b[4*w:4*w+n].decode('latin1'); p=path.split('/'); pw=-(-n//8)*2
        if len(p)<7 or p[5] not in STEP: continue
        cnt=int(i4[w+pw+2]); start=w+pw+48
        out.setdefault((p[1],p[2],p[3],p[5],p[6].strip()),{})[p[4]]=a[start:start+cnt]
    return out
def series(rec,step):
    """{datetime: value}, interval-ending"""
    o={}
    for d,v in rec.items():
        t0=dt.datetime.strptime(d,'%d%b%Y')
        for k,x in enumerate(v):
            if x>-900: o[t0+dt.timedelta(minutes=STEP[step]*(k+1))]=float(x)
    return o
