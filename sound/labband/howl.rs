use crate::fx::*; pub struct Howl; impl Howl { pub fn new()->Self{Self} } impl Fx for Howl { fn set(&mut self,_:&Vals){} fn run(&mut self,_:&mut [f32],_:&mut [f32]){} }
