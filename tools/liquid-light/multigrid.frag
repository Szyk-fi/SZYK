#version 330 core
// Geometric multigrid correction for the dimensionless face-flux equation.
in vec2 uv;out vec4 color;
uniform sampler2D fineCoeff,fineResidual,finePressure,coarsePressure;
uniform int pass,grid;
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy);
 if(any(lessThanEqual(c,ivec2(0)))||any(greaterThanEqual(c,ivec2(grid-1)))){color=vec4(0.);return;}
 if(pass==0){
  // Restrict residual b-Ap, with h² scaling for a 2:1 coarse grid.
  ivec2 o=c*2;float rhs=0.,k=0.;
  for(int j=0;j<4;j++){
   ivec2 p=o+ivec2(j&1,j>>1);
   k+=texelFetch(fineCoeff,p,0).x;
   rhs-=texelFetch(fineResidual,p,0).z;
  }
  color=vec4(max(k*.25,.005),0.,0.,rhs);
 }else{
  float p=texelFetch(finePressure,c,0).r;
  float correction=texture(coarsePressure,uv).r;
  color=vec4(p+correction,0.,0.,1.);
 }
}
