import type { Board } from './design-board';

type Point = [number, number];
export type Mark = { tool: string; points: Point[]; text?: string };

function block(x: number, y: number, w: number, h: number, text: string): Mark[] {
  return [
    { tool: 'Box', points: [[x,y],[x+w,y],[x+w,y+h],[x,y+h],[x,y]] },
    { tool: 'Text', points: [[x+16,y+34]], text },
  ];
}

export const starters: Record<string, Mark[]> = {
  'Blank project': [],
  'Pricing page': [
    ...block(40,30,920,60,'Studio                                      Plans           FAQ           Sign in'),
    ...block(40,110,920,125,'Choose a plan for your team'),
    ...['Free', 'Pro', 'Business'].flatMap((title, i) => [
      ...block(40+312*i,260,280,280,title),
      ...block(60+312*i,462,240,54,i === 2 ? 'Contact sales' : 'Get started'),
    ]),
    ...block(40,570,920,90,'Compare features'),
  ],
  'Analytics dashboard': [
    ...block(30,30,200,640,'Workspace'),
    ...block(250,30,720,70,'Overview                                          Last 30 days'),
    ...['Visits','Orders','Revenue'].flatMap((title,i) => block(250+244*i,120,232,115,title)),
    ...block(250,255,720,230,'Revenue trend'),
    { tool:'Pen', points:[[275,445],[390,378],[510,413],[600,344],[760,361],[940,300]] },
    ...block(250,505,720,165,'Latest orders'),
  ],
};

// Only geometry and short names enter the project. No remote assets or code.
export async function importFrames(file: File): Promise<Board> {
  if (file.size > 5_000_000) throw Error('Choose a Figma JSON export smaller than 5 MB.');
  const source = JSON.parse(await file.text());
  const items: Board['items'] = [];
  const nodes = [source?.document ?? source];
  while (nodes.length) {
    const node = nodes.pop();
    if (!node || node.visible === false) continue;
    if (node.type !== 'FRAME') {
      if (Array.isArray(node.children)) {
        for (let i=node.children.length-1; i>=0; i--) nodes.push(node.children[i]);
      }
      continue;
    }
    const box = node.absoluteBoundingBox;
    if (!box || ![box.x,box.y,box.width,box.height].every(Number.isFinite)
      || Math.max(Math.abs(box.x),Math.abs(box.y)) > 1e7 || Math.min(box.width,box.height)<1
      || Math.max(box.width,box.height)>100000) throw Error('Invalid frame bounds.');
    if (items.length >= 100) throw Error('Export up to 100 top-level frames at once.');
    const name = typeof node.name === 'string' && node.name.trim() || 'Frame ' + (items.length+1);
    items.push({id:crypto.randomUUID(), name:name.slice(0,100), x:box.x, y:box.y, width:box.width, height:box.height});
  }
  if (!items.length) throw Error('No visible Figma frames with absoluteBoundingBox found.');
  const left = Math.min(...items.map(i=>i.x)), top = Math.min(...items.map(i=>i.y));
  for (const item of items) { item.x -= left; item.y -= top; }
  return { items, view:{x:30,y:100,zoom:Math.max(.05,Math.min(.5,600/Math.max(...items.map(i=>i.x+i.width))))} };
}
