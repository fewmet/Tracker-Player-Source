mod bits; mod fx; mod howl; mod lab;
use std::io::Write;
const LOOK:[([f32;4],f32,f32,f32,[f32;3],f32);8]=[([0.5,0.4,2.2,1400.],0.,5.8,0.43,[-2.3,0.6,1.2],1.),([2.6,-3.4,3.1,420.],10.,4.7,0.,[-2.3,-1.5,7.6],0.4),([-1.2,-2.4,1.9,1100.],0.,4.9,0.15,[-1.,0.8,3.1],1.),([-0.5,2.1,3.4,370.],0.,5.2,0.,[-0.1,2.,6.4],1.),([0.3,-1.8,-0.7,2600.],0.,6.1,0.48,[1.,2.2,10.5],1.),([-1.7,1.,2.8,320.],0.,8.4,0.21,[-1.,0.8,4.2],1.),([-1.7,-1.2,1.1,1100.],0.,5.4,0.17,[-2.,-0.4,1.3],1.),([0.3,-2.1,7.9,450.],6.,10.,0.,[4.8,8.3,20.],1.)];
fn v(a:&[f32])->fx::Vals{let mut o=[0.0;fx::VALS];o[..a.len()].copy_from_slice(a);o}
fn main(){
 let d=std::env::args().nth(1).unwrap(); let raw=std::fs::read(format!("{d}/in.f32")).unwrap();
 let s:Vec<f32>=raw.chunks(4).map(|b|f32::from_le_bytes([b[0],b[1],b[2],b[3]])).collect();
 let k=lab::measure(&lab::Clip{audio:s.clone(),stereo:true}); println!("look {} {} {} {} {} {} {}",k.loud,k.low,k.mid,k.high,k.punch,k.wide,k.peak);
 for (i,m) in LOOK.iter().enumerate(){ for level in [0.0f32,0.5,1.0]{
  let k=if level<0.5{m.5+(1.-m.5)*level*2.}else{1.}; let p=m.4; let push=if level<0.5{p[0]+(p[1]-p[0])*level*2.}else{p[1]+(p[2]-p[1])*(level-0.5)*2.};
  let mut c=vec![("EQ3-M",v(&[m.0[0]*k,m.0[1]*k,m.0[2]*k,m.0[3]]))];
  if m.1!=0.{c.push(("Visual EQ",v(&[50.,m.1*k,0.5,0.,500.,0.,0.5,1.,5000.,0.,0.5,2.])))}
  if i==3{c.push(("Exciter",v(&[4000.,30.,-10.,0.])))}
  if i==7{c.push(("Visual EQ",v(&[3500.,5.2,0.75,1.,500.,0.,0.5,1.,5000.,0.,0.5,2.])))}
  c.push(("Stereowise",v(&[100.,100.,m.2])));
  let q=m.3; let b=|t:f32,x:f32,r:f32,a:f32|[t*q,x,a,120.,1.+(r-1.)*q,0.];
  let mut w=vec![]; w.extend(b(-18.,200.,3.5,25.));w.extend(b(-20.,1000.,2.5,25.));w.extend(b(-22.,5000.,2.5,8.));w.extend(b(-24.,0.,2.5,8.)); w.extend([0.,1.5*q]);
  c.push(("Multi-Band Comp 1",v(&w))); c.push(("Clean Limiter 1",v(&[push,-0.5,1.,1.,0.,1.])));
  let mut fx:Vec<_>=c.iter().map(|(n,v)|{let mut f=fx::make(n).unwrap();f.set(v);f}).collect();
  let (mut l,mut r):(Vec<f32>,Vec<f32>)=(s.iter().step_by(2).copied().collect(),s.iter().skip(1).step_by(2).copied().collect());
  for (l,r) in l.chunks_mut(128).zip(r.chunks_mut(128)){for f in &mut fx{f.run(l,r)}}
  let mut f=std::io::BufWriter::new(std::fs::File::create(format!("{d}/r{i}_{}.f32",(level*10.) as i32)).unwrap());
  for (a,b) in l.iter().zip(&r){f.write_all(&a.to_le_bytes()).unwrap();f.write_all(&b.to_le_bytes()).unwrap()}
 }}
}
