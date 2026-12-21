cbuffer Frame : register(b0) {
    float4 view; // focal scale x/y, time, yaw
    float4 tintA;
    float4 tintB;
    float4 mesh; // vertex stride in the grid, wireframe
};
struct Fragment {
    float4 position : SV_Position;
    float3 color : COLOR;
    noperspective float2 grid : TEXCOORD;
};
float3 rotate3(float3 p) {
    float s,c;
    sincos(view.w+view.z*0.57,s,c);
    p.xz=float2(c*p.x+s*p.z,c*p.z-s*p.x);
    sincos(0.28+0.56*sin(view.z*0.73),s,c);
    p.yz=float2(c*p.y-s*p.z,s*p.y+c*p.z);
    sincos(view.z*0.27-0.34,s,c);
    p.xy=float2(c*p.x-s*p.y,s*p.x+c*p.y);
    return p;
}
Fragment vertex(float4 pos:POSITION,float4 normal:NORMAL,uint id:SV_VertexID) {
    Fragment f;
    float3 p=rotate3(pos.xyz), n=rotate3(normal.xyz);
    float d=6-p.z;
    f.position=float4(p.x*view.x,-p.y*view.y,d-1,d);
    float3 eye=normalize(float3(0,0,6)-p);
    float3 light=float3(-0.46,-0.71,0.53);
    float fresnel=pow(saturate(1-abs(dot(n,eye))),3);
    float spec=pow(max(0,dot(n,normalize(eye+light))),36);
    float bottom=pow(max(0,dot(n,float3(0.62,0.64,0.45))),8);
    float3 base=lerp(tintA.xyz,tintB.xyz,0.5+0.5*cos(pos.w+view.z*0.64));
    f.color=base*((0.27+max(0,dot(n,light))*0.8+bottom*0.38+fresnel*0.8)*(1+0.09*p.z)*(1+0.085*normal.w))
        +float3(235,250,255)*(spec*0.9+fresnel*0.18);
    f.grid=float2(id%(uint)mesh.x,id/(uint)mesh.x);
    return f;
}
float4 pixel(Fragment f):SV_Target{
    float3 rgb=f.color;
    if(mesh.y>0){
        float2 g=frac(f.grid);
        float edge=min(abs(g.x-g.y),min(min(g.x,g.y),min(1-g.x,1-g.y)));
        rgb*=edge<0.065?1.6:0.11;
    }
    return float4(floor(clamp(rgb,0,255))/255,1);
}
