import type { Paper } from "./edition";

// Repeat across the foreground so every camera position has a stretch of home.
// Use the plate’s ink and paper for opaque roofs and hatched walls.
function Fir({ x, height }: { x: number; height: number }) {
  return <g transform={`translate(${x} 0) scale(${height/64})`}>
    <path d="M0 0V-63" strokeWidth="2" />
    {Array.from({length:14},(_,i) => {
      const y = -61+i*3.7, w = 2+i*.87;
      return <path key={i} d={`M${-w} ${y+7} Q-4 ${y+6} 0 ${y} Q5 ${y+6} ${w} ${y+7} L0 ${y+3}Z`} fill="currentColor"/>;
    })}
  </g>;
}

export function Hamlet({ lots, period }: {lots: Paper["lots"]; period: number}) {
  if (!lots.length) return null;
  const shown = lots;
  return <g data-hamlet="" strokeWidth="1.15">
    {[0,period/2].map(base => shown.map((p,i) => {
      const x = base + 78 + [0,3,1,4,2,5][i]*period/12 + p.seed%16;
      const w = 26 + Math.min(14,p.done*3);
      const glass = p.lit ? "var(--oh-amber, #d89c36)" : "currentColor";
      return <g key={base+":"+p.id} transform={`translate(${x} 286)`}>
        {Array.from({length:Math.min(5,p.count)},(_,j) =>
          <Fir key={j} x={[-27,w+23,-41,w+36,-14][j]} height={32+(p.seed+j*17)%26+Math.min(16,p.count)}/>)}
        <g fill="var(--oh-content)">
          <path d={`M-14 0V-23L0 -40H${w}L${w+14} -23V0Z`}/>
          <path d={`M${w-8} -36v-12h6v19M${w-10} -48h10`}/>
          <path d={`M-17 -21L0 -42L16 -22H${w+17}L${w} -42H0M14 -22V0`}/>
          {Array.from({length:9},(_,k)=><path key={k} d={`M${2+k*w/9} -40l13 17`}/>)}
          {Array.from({length:6},(_,k)=><path key={k} d={`M15 ${-19+k*3}h${w-2}`} opacity=".55"/>)}
          <path d="M-4 0v-15h8V0M-4 -25h8v6h-8Z" fill="currentColor"/>
          {[19,w+2].map(a=><g key={a}>
            <rect x={a} y="-16" width="7" height="10" fill={glass}/>
            <path d={`M${a} -11h7m-3.5 -5v10`} stroke="var(--oh-content)" strokeWidth=".8"/>
          </g>)}
        </g>
        <path d={`M-26 1q27 -2 ${w+54} 0M-19 4h${w+28}`}/>
      </g>;
    }))}
  </g>;
}
