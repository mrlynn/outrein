import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Chronicle } from "./Chronicle";
import { edition, type Desk } from "./edition";
import { Delivery } from "./Delivery";

vi.mock("../art/Panorama", () => ({ Panorama: () => null }));
const date = new Date(2026,0,1,8);
const stamp = new Date(2025,11,31,19).toISOString();
const old = new Date(2025,11,31,17).toISOString();
function fixture(): Desk {
  return {
    projects:[{id:"a",name:"Garden",createdAt:old}],
    chats:[{id:"x",projectId:"a",title:"Plan",updatedAt:stamp},
      {id:"y",projectId:"a",title:"Private",updatedAt:stamp,archivedAt:stamp}],
    threads:[{id:"1",title:"Test",state:"review",projectId:"a",updatedAt:old},
      {id:"2",title:"Done",state:"done",projectId:"a",updatedAt:old},
      {id:"3",title:"Active",state:"working",projectId:"a",updatedAt:stamp}],
    night:{id:"n",summary:"Possible connection",pending:1,endedAt:stamp},
    chat:vi.fn(), journal:vi.fn(), project:vi.fn(),
  };
}
it("uses the local previous evening across a year boundary and leaves old completed tasks out", () => {
  const desk = fixture();
  const paper = edition(desk,date);
  expect(paper.work.map(t=>t.id)).toEqual(["1","3"]);
  expect(paper.lots[0]).toMatchObject({lit:true,done:1,count:1});
  expect(paper.chats.map(c=>c.id)).toEqual(["x"]);
  expect(paper.night?.id).toBe("n");
  expect(edition(desk,new Date(2026,0,2)).night).toBeNull();
});
it("keeps a busy cottage in the illustration after six newer projects",()=>{
  const desk=fixture();
  for(let i=0;i<7;i++) desk.projects.push({id:String(i),createdAt:stamp,name:"New"});
  const paper=edition(desk,date);
  expect(paper.lots).toHaveLength(6);
  expect(paper.lots.some(p=>p.id==="a")).toBe(true);
});
it.each([["Read the entry","journal","n"],["Plan","chat","x"],["Test","project","a"]] as const)(
  "opens the source of %s", (text,key,id)=>{
    const desk=fixture();
    render(<Chronicle date={date} desk={desk} paper={edition(desk,date)}/>);
    fireEvent.click(screen.getByRole("button",{name:/Read the Morning/}));
    fireEvent.click(screen.getByRole("button",{name:new RegExp(text)}));
    expect(desk[key]).toHaveBeenCalledWith(id);
  });
it("restores both perches when typing interrupts the flight",()=>{
  vi.useFakeTimers();
  const cancel=vi.fn();
  const original = HTMLElement.prototype.animate;
  HTMLElement.prototype.animate = vi.fn(()=>({cancel})) as unknown as typeof original;
  const target={current:null as HTMLButtonElement|null};
  const view=render(<><div className="pip-brand"/><main><button ref={target}/><Delivery day="test" target={target}/></main></>);
  try {
    const bird=document.querySelector<HTMLElement>(".edition-flight")!;
    const brand=view.container.querySelector<HTMLElement>(".pip-brand")!;
    brand.getBoundingClientRect=()=>new DOMRect(20,50,50,50);
    target.current!.getBoundingClientRect=()=>new DOMRect(300,250,500,32);
    act(()=>vi.advanceTimersByTime(700));
    expect(document.querySelectorAll(".pip-away")).toHaveLength(2);
    expect(bird.hidden).toBe(false);
    fireEvent.keyDown(window,{key:"x"});
    expect(document.querySelectorAll(".pip-away")).toHaveLength(0);
    expect(bird.hidden).toBe(true);
    expect(cancel).toHaveBeenCalled();
  } finally {view.unmount();HTMLElement.prototype.animate = original;vi.useRealTimers();}
});

it("draws a project once per half period and lights both windows during work",async()=>{
  const { Hamlet }=await import("./Hamlet");
  const desk=fixture();
  const draw=()=> <svg><Hamlet lots={edition(desk,date).lots} period={1800}/></svg>;
  const view=render(draw());
  expect(view.container.querySelectorAll('rect[fill*="amber"]')).toHaveLength(4);
  desk.threads=[];
  view.rerender(draw());
  expect(view.container.querySelectorAll('rect[fill*="amber"]')).toHaveLength(0);
  desk.projects=[];
  view.rerender(draw());
  expect(view.container.querySelector("[data-hamlet]")).toBeNull();
});
