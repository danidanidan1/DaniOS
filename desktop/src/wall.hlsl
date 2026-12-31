cbuffer C : register(b0) { float2 res; float t; float beat; float2 mouse; float now; float snow; float4 S0, S1, K[5]; };
float hash(float2 p) { return frac(sin(dot(p, float2(127.1, 311.7))) * 43758.5453); }
float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1); }
static const float4 A[5] = { float4(.44,.10,1.05,.3), float4(.52,.12,.95,1.5), float4(.60,.11,1.15,2.6), float4(.69,.09,.90,3.9), float4(.80,.08,1.2,5.0) };
static const float D[5] = { .30, .24, .20, .22, .26 };
static const float2 V[5] = { float2(.090,.9), float2(-.070,1), float2(.110,.9), float2(-.085,1), float2(.060,1) };
float4 ps(float4 p : SV_Position) : SV_Target {
  float2 q = p.xy / res; float u = q.x, v = q.y; const float P = 6.2831853;
  float3 c = lerp(S0.rgb, S1.rgb, .6*v + .4*u);
  float b = (u - .62) / .42, l = (u - .62) / .33; float body = .35 + .65*exp(-b*b), edge = exp(-l*l) * .35;
  // a few quiet stars in the dark part, each one breathing at its own pace
  [branch] if (v < .65) { float2 sp = p.xy + mouse * 6, cell = floor(sp / 46), o = float2(hash(cell), hash(cell + 7)) * 34 + 6; float has = step(.80, hash(cell + 3)); float ds = length(sp - cell*46 - o);
  [branch] if (has * step(ds, 5) > 0) c += exp(-ds*ds / (.5 + hash(cell + 11)*.9)) * (.16 + .22*sin(now*(.3 + hash(cell + 5)) + hash(cell)*6.28)) * saturate(1.1 - v*1.7); }
  // a shooting star in the dark upper sky, every 40 to 90 seconds
  float slot = floor(now / 65), age = now - slot*65 - hash(float2(slot, 3))*25;
  [branch] if (age > 0 && age < 1.3) {
    float side = hash(float2(slot, 9)) < .5 ? -1 : 1;
    float2 from = float2(.18 + .64*hash(float2(slot, 5)), .04 + .12*hash(float2(slot, 7))) * res, dir = normalize(float2(side, .36));
    float2 rel = p.xy - (from + dir * age * res.y * .34); float along = -dot(rel, dir), off = abs(dot(rel, float2(-dir.y, dir.x)));
    float tail = res.y * .13 * saturate(age*2.5); float f = saturate(1 - along/tail) * step(0, along);
    float fade = saturate(age*5) * saturate((1.3 - age)*1.6);
    c += fade * (float3(.75,.85,1) * f*f * exp(-off*off/2.2) * 1.0 + float3(.8,.9,1) * exp(-dot(rel,rel)/7) * .9);
  }
  [unroll] for (int i = 0; i < 5; i++) {
    float2 q2 = q + mouse * float2(.010, .007) * (i + 1) * .55; u = q2.x; v = q2.y;
    float ph = V[i].x * t * 1.7, br = 1 + .10*sin(t*.11 + i*1.9) + beat*(.28 + .10*i);
    float e = A[i].x + A[i].y*br*sin(P*u*A[i].z*.8 + A[i].w + ph) + .035*sin(P*u*2.1 + A[i].w*1.7 - ph*1.3) - (u - .5)*.16;
    float d = v - e; [branch] if (d*res.y > -4) { float k = saturate(d*res.y/1.5 + .5) * exp(-max(d,0)/D[i]*2.2) * body * .62 * V[i].y;
    c = c*(1 - k*.75) + K[i].rgb*k*(1 + beat*.35); float g = d*res.y/1.1, s = (u - frac(t*.021 + i*.23)*1.6 + .3) / .12;
    c += exp(-g*g) * edge * (1 + .9*exp(-s*s) + beat*2.2) * (K[i].rgb*.6 + .4); }
  }
  u = q.x; v = q.y; float2 w = float2((u - .55)/.8, (v - .55)/.9); c *= 1 - .45*saturate(dot(w,w));
  if (snow > 0) {
    // three depths of soft flakes, one per grid cell, more of them up behind the clock than down at the dock
    float calm = 1 - .65*smoothstep(.66, .92, v), crown = 1 + .5*exp(-((u-.5)*(u-.5))/.05 - ((v-.2)*(v-.2))/.06);
    [unroll] for (int j = 0; j < 3; j++) {
      float size = 58 + 37*j, fall = 13 + 11*j, z = (j + 1) / 3.0;
      float2 g = p.xy + mouse * (5 + 9*j); g.y -= now * fall; g.x += sin(now*.21 + j*2.1 + g.y/230) * 16*z;
      float2 id = floor(g / size) + j*31, at = g - (floor(g / size) + .5) * size;
      float a = hash(id); [branch] if (a < .46*calm*crown) { float b = hash(id + 5.3), r = (1.0 + 1.1*j) * (.65 + .7*b);
      float2 o = (float2(hash(id + 1.7), hash(id + 2.9)) - .5) * size * .55 + float2(sin(now*(.5 + b*.6) + a*6.28), cos(now*.4 + b*6.28)*.4) * size * .10;
      float d = length(at - o);
      c += (1 - smoothstep(r*.25, r*1.5, d)) * (.20 + .14*j) * (.6 + .4*b) * calm * float3(.82,.88,1) * snow; }
    }
  }
  return float4(c + (frac(52.98292*frac(dot(p.xy, float2(.06711056,.00583715)))) - .5)/255, 1);
}
