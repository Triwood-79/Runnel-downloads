export type Point={x:number;y:number};
export type Rect=Point&{width:number;height:number};
export type ResizeHandle="n"|"ne"|"e"|"se"|"s"|"sw"|"w"|"nw";
export type DragMode="draw"|"move"|ResizeHandle;
export const resizeHandles:ResizeHandle[]=["nw","n","ne","e","se","s","sw","w"];
const clamp=(value:number,min:number,max:number)=>Math.max(min,Math.min(max,value));

// Coordinates stay in original-frame pixels, independently of WebView DPI/size.
export function dragRegion(mode:DragMode,start:Point,point:Point,original:Rect|undefined,width:number,height:number):Rect{
 if(mode==="draw"||!original)return{x:Math.min(start.x,point.x),y:Math.min(start.y,point.y),width:Math.abs(start.x-point.x),height:Math.abs(start.y-point.y)};
 const dx=point.x-start.x,dy=point.y-start.y;
 if(mode==="move")return{...original,x:clamp(original.x+dx,0,width-original.width),y:clamp(original.y+dy,0,height-original.height)};
 let left=original.x,top=original.y,right=left+original.width,bottom=top+original.height;
 if(mode.includes("w"))left=clamp(left+dx,0,right-2);
 if(mode.includes("e"))right=clamp(right+dx,left+2,width);
 if(mode.includes("n"))top=clamp(top+dy,0,bottom-2);
 if(mode.includes("s"))bottom=clamp(bottom+dy,top+2,height);
 return{x:left,y:top,width:right-left,height:bottom-top};
}
