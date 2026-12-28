use std::collections::HashMap;
use crate::diag::{Diag, Span};
use crate::lexer::Part;
use crate::parser::{AssignOp, BinOp, Expr, Func, Program, Stmt, Type, UnOp};

fn llvm(ty: &Type) -> String {
    match ty {
        Type::I32 | Type::U32 => "i32".into(),
        Type::I64 | Type::U64 | Type::Usize | Type::Isize => "i64".into(),
        Type::I8 | Type::U8 => "i8".into(),
        Type::I16 | Type::U16 => "i16".into(),
        Type::Bool => "i1".into(),
        Type::Str | Type::Ptr(_) | Type::Array(_,_) | Type::Slice(_) | Type::Struct(_) => "ptr".into(),
        Type::Void => "void".into(),
        Type::Opt(inner) => llvm(inner),
    }
}
fn is_int(ty:&Type)->bool{ ty.is_int() }
fn is_unsigned(ty:&Type)->bool{ matches!(ty, Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize) }

#[derive(Clone)]
struct FnSig { params: Vec<Type>, ret: Type }
#[derive(Clone)]
struct StructInfo { fields: Vec<(String, Type)>, name: String }
impl StructInfo {
    fn field_index(&self, name:&str)->Option<(usize,Type)>{ self.fields.iter().enumerate().find(|(_, (n,_))| n==name).map(|(i,(_,t))| (i,t.clone())) }
    fn llvm_name(&self)->String{ format!("%struct.{}", self.name) }
}

#[derive(Default)]
struct Gen {
    globals: String,
    body: String,
    scopes: Vec<HashMap<String,(Type,String,bool)>>, // name -> (type, ptr, is_ptr_slot)
    funcs: HashMap<String,FnSig>,
    structs: HashMap<String,StructInfo>,
    n: usize,
    loop_stack: Vec<(String,String)>,
    terminated: bool,
}

impl Gen {
    fn fresh(&mut self,p:&str)->String{ self.n+=1; format!("{}{}",p,self.n) }
    fn line(&mut self,s:String){ if self.terminated {return;} self.body.push_str("  "); self.body.push_str(&s); self.body.push('\n'); }
    fn label(&mut self,name:&str){ self.body.push_str(&format!("{}:\n",name)); self.terminated=false; }
    fn br(&mut self,l:&str){ if self.terminated {return;} self.line(format!("br label %{}",l)); self.terminated=true; }
    fn cond_br(&mut self,c:&str,t:&str,e:&str){ if self.terminated {return;} self.line(format!("br i1 {}, label %{}, label %{}",c,t,e)); self.terminated=true; }
    fn push_scope(&mut self){ self.scopes.push(HashMap::new()); }
    fn pop_scope(&mut self){ self.scopes.pop(); }
    fn define(&mut self,name:String,ty:Type,ptr:String,span:Span)->Result<(),Diag>{
        let sc=self.scopes.last_mut().unwrap();
        if sc.contains_key(&name) { return Err(Diag::new("E106", format!("variable `{}` already exists", name), span)); }
        sc.insert(name,(ty,ptr,false)); Ok(())
    }
    fn lookup(&self,name:&str,span:Span)->Result<(Type,String),Diag>{
        for sc in self.scopes.iter().rev(){ if let Some((t,p,_))=sc.get(name){ return Ok((t.clone(),p.clone())); } }
        Err(Diag::new("E101", format!("undeclared variable `{}`", name), span))
    }

    fn string(&mut self,s:&str)->String{
        let name=self.fresh("@.s"); let mut data=String::new();
        for &b in s.as_bytes(){ if (32..127).contains(&b) && b!=b'"' && b!=b'\\' { data.push(b as char); } else { data.push_str(&format!("\\{:02X}", b)); } }
        self.globals.push_str(&format!("{} = private unnamed_addr constant [{} x i8] c\"{}\\00\"\n", name, s.len()+1, data));
        name
    }

    fn load(&mut self,ty:&Type,ptr:&str)->String{ let r=self.fresh("%t"); let t=self.llvm_for_alloca(ty); self.line(format!("{} = load {}, ptr {}", r, t, ptr)); r }
    fn store(&mut self,ty:&Type,val:&str,ptr:&str){ let t=self.llvm_for_alloca(ty); self.line(format!("store {} {}, ptr {}", t, val, ptr)); }
    fn struct_llvm_type(&self, name:&str)->String{
        if let Some(si)=self.structs.get(name){ let fields:Vec<String>=si.fields.iter().map(|(_,t)| llvm(t)).collect(); format!("{{ {} }}", fields.join(", ")) } else { "ptr".into() }
    }
    fn llvm_for_alloca(&self, ty:&Type)->String{
        match ty { Type::Struct(n)=>self.struct_llvm_type(n), Type::Array(n,inner)=>format!("[{} x {}]", n, llvm(inner)), _=>llvm(ty) }
    }
    fn alloca(&mut self,ty:&Type)->String{ let p=self.fresh("%v"); let t=self.llvm_for_alloca(ty); self.line(format!("{} = alloca {}", p, t)); p }

    fn mismatch(want:&Type, got:&str, span:Span)->Diag{ Diag::new("E102", format!("type mismatch: expected `{}`, found {}", want.name(), got), span) }
    fn int_fits(ty:&Type,n:i128)->bool{ match ty { Type::I32=>i32::try_from(n).is_ok(), Type::I64|Type::Isize|Type::Usize=>i64::try_from(n).is_ok(), Type::I8=>i8::try_from(n).is_ok(), Type::I16=>i16::try_from(n).is_ok(), Type::U8=>u8::try_from(n).is_ok(), Type::U16=>u16::try_from(n).is_ok(), Type::U32=>u32::try_from(n).is_ok(), Type::U64=>u64::try_from(n).is_ok(), _=>false } }
    fn int_literal(&self,n:i128,ty:&Type,span:Span)->Result<String,Diag>{ if !is_int(ty) { return Err(Self::mismatch(ty, "a number", span)); } if !Self::int_fits(ty,n){ return Err(Diag::new("E103", format!("number out of range for `{}`", ty.name()), span)); } Ok(n.to_string()) }

    fn expr_type(&self,e:&Expr)->Result<Option<Type>,Diag>{
        Ok(match e {
            Expr::Int(..)=>None,
            Expr::Bool(..)=>Some(Type::Bool),
            Expr::Str(..)=>Some(Type::Str),
            Expr::Null(..)=>None,
            Expr::Zero(..)=>None,
            Expr::Var(name,span)=>Some(self.lookup(name,*span)?.0),
            Expr::Group(inner,_)=>self.expr_type(inner)?,
            Expr::Unary{op:UnOp::Not,..}=>Some(Type::Bool),
            Expr::Unary{op:UnOp::Neg,expr,..}=>self.expr_type(expr)?,
            Expr::Binary{op,left,right,..}=>match op {
                BinOp::Add|BinOp::Sub|BinOp::Mul|BinOp::Div|BinOp::Mod => { let l=self.expr_type(left)?; let r=self.expr_type(right)?; l.or(r) }
                BinOp::NullCoalesce => { let l=self.expr_type(left)?; l.and_then(|t| t.inner().cloned()) }
                _=>Some(Type::Bool)
            },
            Expr::Call{name,span,..}=>{ let sig=self.funcs.get(name).ok_or_else(|| Diag::new("E101", format!("undeclared function `{}`",name), *span))?; if sig.ret==Type::Void {None} else {Some(sig.ret.clone())} }
            Expr::AddrOf(inner,_)=>{ match self.expr_type(inner)? { Some(t)=>Some(Type::Ptr(Box::new(t))), None=>None } }
            Expr::Deref(inner,_)=>{ match self.expr_type(inner)? { Some(Type::Ptr(t))=>Some(*t), _=>None } }
            Expr::Field{expr,field,span}=>{ let t=self.expr_type(expr)?; if let Some(Type::Struct(n))=t { let si=self.structs.get(&n).ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", n), *span))?; Some(si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on `{}`", field, n), *span))?.1) } else { None } }
            Expr::ArrowField{expr,field,span}=>{ let t=self.expr_type(expr)?; if let Some(Type::Ptr(inner))=t { if let Type::Struct(n)=*inner { let si=self.structs.get(&n).ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", n), *span))?; Some(si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on `{}`", field, n), *span))?.1) } else {None} } else {None} }
            Expr::Index{expr,..}=>{ match self.expr_type(expr)? { Some(Type::Array(_,inner))|Some(Type::Slice(inner))=>Some(*inner), Some(Type::Ptr(inner))=>Some(*inner), _=>None } }
            Expr::Slice{expr,..}=>{ match self.expr_type(expr)? { Some(Type::Array(_,inner))=>Some(Type::Slice(inner)), Some(Type::Slice(inner))=>Some(Type::Slice(inner)), _=>None } }
            Expr::Cast{ty,..}=>Some(ty.clone()),
            Expr::StructLit{name,..}=>Some(Type::Struct(name.clone())),
        })
    }

    fn eval(&mut self,e:&Expr,hint:Option<Type>)->Result<(Type,String),Diag>{
        match e {
            Expr::Null(span)=>{ let ty=match hint { Some(t) if t.is_optional()=>t, Some(t)=>return Err(Diag::new("E104", format!("cannot assign `null` to non-optional type `{}`", t.name()), *span)), None=>return Err(Diag::new("E104","cannot infer type for `null` here", *span)) }; let v=match &ty { Type::Opt(inner)=> if matches!(inner.as_ref(), Type::Str|Type::Ptr(_)) {"null".into()} else if matches!(inner.as_ref(), Type::Bool) {"false".into()} else {"0".into()}, _=>"0".into() }; Ok((ty,v)) }
            Expr::Zero(span)=>{ let ty=hint.ok_or_else(|| Diag::new("E010","cannot infer type for zero initializer", *span))?; let v = match &ty { Type::Bool=>"false".into(), Type::Str|Type::Ptr(_)|Type::Opt(_)=>"null".into(), Type::Struct(_)|Type::Array(_,_)|Type::Slice(_)=>"zeroinitializer".into(), _=>"0".into() }; Ok((ty,v)) }
            Expr::Int(n,span)=>{ let ty=match &hint { Some(t) if t.is_int()=>t.clone(), Some(t)=>return Err(Self::mismatch(t,"a number",*span)), None=> if i32::try_from(*n).is_ok(){Type::I32}else if i64::try_from(*n).is_ok(){Type::I64}else{return Err(Diag::new("E103","number out of range for `i64`",*span));} }; Ok((ty.clone(), self.int_literal(*n,&ty,*span)?)) }
            Expr::Bool(b,span)=>{ if let Some(t)=&hint { if *t!=Type::Bool { return Err(Self::mismatch(t,"`bool`",*span)); } } Ok((Type::Bool,b.to_string())) }
            Expr::Str(parts,span)=>{ if let Some(t)=&hint { if *t!=Type::Str { return Err(Self::mismatch(t,"`str`",*span)); } } let mut text=String::new(); for p in parts { match p { Part::Lit(s)=>text.push_str(s), Part::Var(..)=>return Err(Diag::new("E105","`{var}` interpolation in string values is only supported in print/println for now", *span)) } } Ok((Type::Str,self.string(&text))) }
            Expr::Var(name,span)=>{ let (ty,ptr)=self.lookup(name,*span)?; if let Some(want)=&hint { if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),*span)); } } let v=self.load(&ty,&ptr); Ok((ty,v)) }
            Expr::Group(inner,_)=>self.eval(inner,hint),
            Expr::Unary{op,expr,span}=>self.eval_unary(*op,expr,*span,hint),
            Expr::Binary{op,left,right,span}=>self.eval_binary(*op,left,right,*span,hint),
            Expr::Call{name,args,span}=>self.eval_call(name,args,*span,hint),
            Expr::AddrOf(inner,span)=>self.eval_addr(inner,*span,hint),
            Expr::Deref(inner,span)=>{ let (inner_ty,_)=self.eval(inner,None)?; let pointee = match &inner_ty { Type::Ptr(t)=>t.as_ref().clone(), Type::Opt(t) if matches!(t.as_ref(), Type::Ptr(_)) => { if let Type::Ptr(p)=t.as_ref(){*p.clone()} else {return Err(Diag::new("E108","cannot dereference this value",*span));} }, _=>return Err(Diag::new("E108","cannot dereference a non-pointer value", *span)) }; let (pt,pv)=self.eval(inner,None)?; let _=pt; let r=self.load(&pointee,&pv); if let Some(want)=&hint { if pointee!=*want { return Err(Self::mismatch(want,&format!("`{}`",pointee.name()),*span)); } } Ok((pointee,r)) }
            Expr::Field{expr,field,span}=>self.eval_field(expr,field,*span,hint,false),
            Expr::ArrowField{expr,field,span}=>self.eval_field(expr,field,*span,hint,true),
            Expr::Index{expr,index,span}=>self.eval_index(expr,index,*span,hint),
            Expr::Slice{expr,span}=>{ // return ptr (decay) for now
                let (ty,ptr)=self.eval_lvalue(expr)?; match &ty { Type::Array(_,inner)=>{ let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, i64 0", r, self.array_llvm(&ty)?, ptr)); if let Some(want)=&hint { let want_slice=Type::Slice(inner.clone()); if *want!=want_slice && *want!=Type::Ptr(inner.clone()) { return Err(Self::mismatch(want,&format!("`{}`",want_slice.name()),*span)); } } Ok((Type::Slice(inner.clone()), r)) }, Type::Slice(_)=>{ let v=self.load(&ty,&ptr); if let Some(want)=&hint { if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),*span)); } } Ok((ty,v)) }, _=>Err(Diag::new("E102","slice syntax `[:]` requires an array or slice", *span)) }
            }
            Expr::Cast{expr,ty,span}=>{ let (src_ty,val)=self.eval(expr,None)?; if src_ty==*ty { return Ok((ty.clone(),val)); } // simple int->int / int->ptr / ptr->ptr casts
                let r=self.fresh("%t"); let dst=llvm(ty); let src=llvm(&src_ty);
                if is_int(&src_ty) && is_int(ty) { self.line(format!("{} = sext {} {}, to {}", r, src, val, dst)); Ok((ty.clone(),r)) }
                else if is_int(&src_ty) && matches!(ty, Type::Ptr(_)) { self.line(format!("{} = inttoptr {} {}, to ptr", r, src, val)); Ok((ty.clone(),r)) }
                else if matches!(src_ty, Type::Ptr(_)) && is_int(ty) { self.line(format!("{} = ptrtoint ptr {}, to {}", r, val, dst)); Ok((ty.clone(),r)) }
                else if matches!(src_ty, Type::Ptr(_)) && matches!(ty, Type::Ptr(_)) { Ok((ty.clone(),val)) }
                else { Err(Diag::new("E102", format!("unsupported cast from `{}` to `{}`", src_ty.name(), ty.name()), *span)) }
            }
            Expr::StructLit{name,fields,span}=>self.eval_struct_lit(name,fields,*span,hint),
        }
    }

    fn array_llvm(&self, ty:&Type)->Result<String,Diag>{ match ty { Type::Array(n,inner)=>Ok(format!("[{} x {}]", n, llvm(inner))), _=>Err(Diag::new("E000","internal: not array", Span{start:0,end:0})) } }

    fn eval_unary(&mut self,op:UnOp,expr:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        match op {
            UnOp::Neg => {
                let want = match &hint { Some(t) if t.is_int()=>Some(t.clone()), Some(other)=>return Err(Self::mismatch(other,"a number",span)), None=>self.expr_type(expr)? };
                if let Expr::Int(n,_) = expr { let ty = want.unwrap_or_else(|| if i32::try_from(-*n).is_ok(){Type::I32}else{Type::I64}); return Ok((ty.clone(), self.int_literal(-*n,&ty,span)?)); }
                let (ty,v)=self.eval(expr,want)?; if !is_int(&ty){ return Err(Diag::new("E102", format!("type mismatch: cannot apply `-` to `{}`", ty.name()), expr.span())); }
                let r=self.fresh("%t"); self.line(format!("{} = sub {} 0, {}", r, llvm(&ty), v)); Ok((ty,r))
            }
            UnOp::Not => { if let Some(want)=&hint { if *want!=Type::Bool { return Err(Self::mismatch(want,"`bool`",span)); } } let (ty,v)=self.eval(expr,Some(Type::Bool))?; if ty!=Type::Bool { return Err(Diag::new("E102", format!("type mismatch: cannot apply `!` to `{}`", ty.name()), span)); } let r=self.fresh("%t"); self.line(format!("{} = xor i1 {}, true", r, v)); Ok((Type::Bool,r)) }
        }
    }

    fn numeric_type(&self,left:&Expr,right:&Expr,hint:Option<Type>,span:Span)->Result<Type,Diag>{
        let lt=self.expr_type(left)?; let rt=self.expr_type(right)?; let ty=match (lt,rt,hint.clone()) {
            (Some(a),Some(b),_) if is_int(&a)&&is_int(&b)&&a==b=>a,
            (Some(a),Some(b),_) if is_int(&a)&&is_int(&b)=>return Err(Diag::new("E102", format!("type mismatch: cannot mix `{}` and `{}`", a.name(), b.name()), span)),
            (Some(a),None,_)| (None,Some(a),_) if is_int(&a)=>a,
            (Some(t),_,_) if !is_int(&t)=>return Err(Diag::new("E102", format!("type mismatch: expected a number, found `{}`", t.name()), span)),
            (_,Some(t),_) if !is_int(&t)=>return Err(Diag::new("E102", format!("type mismatch: expected a number, found `{}`", t.name()), span)),
            (None,None,Some(t)) if is_int(&t)=>t,
            (None,None,Some(other))=>return Err(Diag::new("E102", format!("type mismatch: expected `{}`, found a number", other.name()), span)),
            (None,None,None)=>Type::I32,
            _=>Type::I32,
        }; Ok(ty)
    }

    fn eval_binary(&mut self,op:BinOp,left:&Expr,right:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        match op {
            BinOp::Add|BinOp::Sub|BinOp::Mul|BinOp::Div|BinOp::Mod => {
                let ty=self.numeric_type(left,right,hint.clone(),span)?; if let Some(want)=&hint { if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),span)); } }
                let (_,l)=self.eval(left,Some(ty.clone()))?; let (_,r)=self.eval(right,Some(ty.clone()))?;
                let instr = match op { BinOp::Add=>"add", BinOp::Sub=>"sub", BinOp::Mul=>"mul", BinOp::Div=> if is_unsigned(&ty) {"udiv"} else {"sdiv"}, BinOp::Mod=> if is_unsigned(&ty) {"urem"} else {"srem"}, _=>unreachable!() };
                let out=self.fresh("%t"); self.line(format!("{} = {} {} {}, {}", out, instr, llvm(&ty), l, r)); Ok((ty,out))
            }
            BinOp::Lt|BinOp::Le|BinOp::Gt|BinOp::Ge => {
                if let Some(want)=&hint { if *want!=Type::Bool { return Err(Self::mismatch(want,"`bool`",span)); } }
                let ty=self.numeric_type(left,right,None,span)?; let (_,l)=self.eval(left,Some(ty.clone()))?; let (_,r)=self.eval(right,Some(ty.clone()))?;
                let pred = match (op, is_unsigned(&ty)) { (BinOp::Lt,false)=>"slt",(BinOp::Lt,true)=>"ult",(BinOp::Le,false)=>"sle",(BinOp::Le,true)=>"ule",(BinOp::Gt,false)=>"sgt",(BinOp::Gt,true)=>"ugt",(BinOp::Ge,false)=>"sge",(BinOp::Ge,true)=>"uge", _=>unreachable!() };
                let out=self.fresh("%t"); self.line(format!("{} = icmp {} {} {}, {}", out, pred, llvm(&ty), l, r)); Ok((Type::Bool,out))
            }
            BinOp::Eq|BinOp::Neq => {
                if let Some(want)=&hint { if *want!=Type::Bool { return Err(Self::mismatch(want,"`bool`",span)); } }
                let lt=self.expr_type(left)?; let rt=self.expr_type(right)?;
                if matches!(left, Expr::Null(_)) || matches!(right, Expr::Null(_)) {
                    let opt_side = if matches!(left, Expr::Null(_)) { rt } else { lt };
                    let opt_ty = opt_side.ok_or_else(|| Diag::new("E104","cannot infer type for null comparison", span))?;
                    if !opt_ty.is_optional() && !matches!(opt_ty, Type::Ptr(_)) { return Err(Diag::new("E104", format!("cannot compare `{}` with `null`", opt_ty.name()), span)); }
                    let cmp_ty = if opt_ty.is_optional() { opt_ty.clone() } else { Type::Opt(Box::new(opt_ty.clone())) };
                    let (lv,rv) = if matches!(left, Expr::Null(_)) { let (_,r)=self.eval(right,Some(cmp_ty.clone()))?; let (_,l)=self.eval(left,Some(cmp_ty.clone()))?; (l,r) } else { let (_,l)=self.eval(left,Some(cmp_ty.clone()))?; let (_,r)=self.eval(right,Some(cmp_ty.clone()))?; (l,r) };
                    let pred = match op { BinOp::Eq=>"eq", BinOp::Neq=>"ne", _=>unreachable!() }; let out=self.fresh("%t"); self.line(format!("{} = icmp {} {} {}, {}", out, pred, llvm(&cmp_ty), lv, rv)); return Ok((Type::Bool,out));
                }
                let ty = match (lt,rt) { (Some(Type::Bool),_)|(_,Some(Type::Bool))=>Type::Bool, (Some(a),Some(b)) if a.is_optional()||b.is_optional()=>return Err(Diag::new("E108","optional value must be compared with `null` or unwrapped with `??`", span)), (Some(Type::Str),_)|(_,Some(Type::Str))=>return Err(Diag::new("E102","type mismatch: `str` values cannot be compared with `==`/`!=` yet", span)), _=>self.numeric_type(left,right,None,span)? };
                let (_,l)=self.eval(left,Some(ty.clone()))?; let (_,r)=self.eval(right,Some(ty.clone()))?; let pred=match op{BinOp::Eq=>"eq",BinOp::Neq=>"ne",_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = icmp {} {} {}, {}", out,pred,llvm(&ty),l,r)); Ok((Type::Bool,out))
            }
            BinOp::And|BinOp::Or => { if let Some(want)=&hint { if *want!=Type::Bool { return Err(Self::mismatch(want,"`bool`",span)); } } let (_,l)=self.eval(left,Some(Type::Bool))?; let (_,r)=self.eval(right,Some(Type::Bool))?; let instr=match op{BinOp::And=>"and",BinOp::Or=>"or",_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = {} i1 {}, {}", out,instr,l,r)); Ok((Type::Bool,out)) }
            BinOp::NullCoalesce => {
                let lt=self.expr_type(left)?; let opt_ty=lt.ok_or_else(|| Diag::new("E102","cannot infer type for `??` left operand", span))?;
                let inner = opt_ty.inner().cloned().ok_or_else(|| Diag::new("E102", format!("`??` expects an optional type, found `{}`", opt_ty.name()), left.span()))?;
                let (lty,lv)=self.eval(left,Some(opt_ty.clone()))?; let _=lty; let rv=self.value(right,&inner)?;
                let is_null = match &opt_ty { Type::Opt(inner) if matches!(inner.as_ref(), Type::Str|Type::Ptr(_)) => { let r=self.fresh("%t"); self.line(format!("{} = icmp eq ptr {}, null", r, lv)); r } Type::Opt(inner) => { let z = if matches!(inner.as_ref(), Type::Bool) {"false"} else {"0"}; let r=self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, {}", r, llvm(inner), lv, z)); r } _=>{ let r=self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, 0", r, llvm(&opt_ty), lv)); r } };
                let out=self.fresh("%t"); self.line(format!("{} = select i1 {}, {} {}, {} {}", out,is_null,llvm(&inner),rv,llvm(&inner),lv)); Ok((inner,out))
            }
        }
    }

    fn value(&mut self,e:&Expr,want:&Type)->Result<String,Diag>{ let (ty,v)=self.eval(e,Some(want.clone()))?; if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()), e.span())); } Ok(v) }

    fn eval_call(&mut self,name:&str,args:&[Expr],span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        let sig=self.funcs.get(name).cloned().ok_or_else(|| Diag::new("E101", format!("undeclared function `{}`", name), span))?;
        if args.len()!=sig.params.len() { return Err(Diag::new("E102", format!("function `{}` expects {} argument(s), found {}", name, sig.params.len(), args.len()), span)); }
        let mut vals=Vec::new(); for (arg,want) in args.iter().zip(sig.params.iter()) { let v=self.value(arg,want)?; vals.push(format!("{} {}", llvm(want), v)); }
        if sig.ret==Type::Void { if let Some(want)=hint { return Err(Self::mismatch(&want,"`void`",span)); } self.line(format!("call void @{}({})", name, vals.join(", "))); return Ok((Type::Void,"void".into())); }
        if let Some(want)=hint { if want!=sig.ret { return Err(Self::mismatch(&want,&format!("`{}`",sig.ret.name()),span)); } }
        let r=self.fresh("%t"); self.line(format!("{} = call {} @{}({})", r, llvm(&sig.ret), name, vals.join(", "))); Ok((sig.ret,r))
    }

    fn eval_addr(&mut self,inner:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        let (ty,ptr)=self.eval_lvalue(inner)?; let pty=Type::Ptr(Box::new(ty.clone()));
        if let Some(want)=&hint { if *want!=pty { return Err(Self::mismatch(want,&format!("`{}`",pty.name()),span)); } }
        Ok((pty,ptr))
    }

    fn eval_lvalue(&mut self,e:&Expr)->Result<(Type,String),Diag>{
        match e {
            Expr::Var(name,span)=>self.lookup(name,*span),
            Expr::Deref(inner,_)=>{ let (ty,v)=self.eval(inner,None)?; match ty { Type::Ptr(p)=>Ok((*p,v)), _=>Err(Diag::new("E108","cannot dereference a non-pointer value", e.span())) } }
            Expr::Field{expr,field,span}=>self.field_ptr(expr,field,*span,false),
            Expr::ArrowField{expr,field,span}=>self.field_ptr(expr,field,*span,true),
            Expr::Index{expr,index,span}=>self.index_ptr(expr,index,*span),
            _=>Err(Diag::new("E010","expected an assignable location", e.span())),
        }
    }

    fn field_ptr(&mut self,expr:&Expr,field:&str,span:Span,arrow:bool)->Result<(Type,String),Diag>{
        let (base_ty, base_ptr) = if arrow { let (ty,v)=self.eval(expr,None)?; match ty { Type::Ptr(inner)=>match *inner { Type::Struct(n)=>(n,v), _=>return Err(Diag::new("E102","`->` requires pointer to struct", span)) }, _=>return Err(Diag::new("E102","`->` requires a pointer", span)) } } else { let (ty,ptr)=self.eval_lvalue(expr)?; match ty { Type::Struct(n)=>(n,ptr), _=>return Err(Diag::new("E102","field access requires a struct", span)) } };
        let si=self.structs.get(&base_ty).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", base_ty), span))?;
        let (idx,fty)=si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on struct `{}`", field, base_ty), span))?;
        let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 {}", r, self.struct_llvm(&si), base_ptr, idx)); Ok((fty,r))
    }
    fn eval_field(&mut self,expr:&Expr,field:&str,span:Span,hint:Option<Type>,arrow:bool)->Result<(Type,String),Diag>{
        let (fty,ptr)=self.field_ptr(expr,field,span,arrow)?; let v=self.load(&fty,&ptr); if let Some(want)=&hint { if fty!=*want { return Err(Self::mismatch(want,&format!("`{}`",fty.name()),span)); } } Ok((fty,v))
    }
    fn index_ptr(&mut self,expr:&Expr,index:&Expr,span:Span)->Result<(Type,String),Diag>{
        let (arr_ty,arr_ptr)=self.eval_lvalue(expr)?; let (_,idx)=self.eval(index,Some(Type::I64)).or_else(|_| self.eval(index,Some(Type::I32)))?;
        match &arr_ty { Type::Array(_,inner)=>{ let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, {} {}", r, self.array_llvm_t(&arr_ty), arr_ptr, if idx.parse::<i128>().is_ok(){"i64"}else{"i64"}, idx)); Ok((*inner.clone(),r)) }
            Type::Slice(inner)=>{ let base=self.load(&Type::Ptr(inner.clone()), &arr_ptr); let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, {} {}", r, llvm(inner), base, "i64", idx)); Ok((inner.as_ref().clone(),r)) }
            Type::Ptr(inner)=>{ let base=self.load(&Type::Ptr(inner.clone()), &arr_ptr); let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 {}", r, llvm(inner), base, idx)); Ok((inner.as_ref().clone(),r)) }
            _=>Err(Diag::new("E102","indexing requires array, slice, or pointer", span)) }
    }
    fn eval_index(&mut self,expr:&Expr,index:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{ let (ty,ptr)=self.index_ptr(expr,index,span)?; let v=self.load(&ty,&ptr); if let Some(want)=&hint { if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),span)); } } Ok((ty,v)) }

    fn struct_llvm(&self,si:&StructInfo)->String{ let fields:Vec<String>=si.fields.iter().map(|(_,t)| llvm(t)).collect(); format!("{{ {} }}", fields.join(", ")) }
    fn array_llvm_t(&self,ty:&Type)->String{ match ty { Type::Array(n,inner)=>format!("[{} x {}]", n, llvm(inner)), _=>"".into() } }

    fn eval_struct_lit(&mut self,name:&str,fields:&[(String,Expr)],span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        let si=self.structs.get(name).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", name), span))?;
        if let Some(want)=&hint { if *want!=Type::Struct(name.to_string()) { return Err(Self::mismatch(want,&format!("`{}`",name),span)); } }
        let ptr=self.alloca(&Type::Struct(name.to_string()));
        // zero/init not necessary; store each field
        for (fname, fexpr) in fields {
            let (idx,fty)=si.field_index(fname).ok_or_else(|| Diag::new("E102", format!("no field `{}` on struct `{}`", fname, name), fexpr.span()))?;
            let v=self.value(fexpr,&fty)?; let fp=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 {}", fp, self.struct_llvm(&si), ptr, idx)); self.store(&fty,&v,&fp);
        }
        // return as pointer value representing struct (simplified)
        let v=self.load(&Type::Struct(name.to_string()), &ptr);
        Ok((Type::Struct(name.to_string()), v))
    }

    fn print_lit(&mut self,s:&str){ let v=self.string(s); let f=self.string("%s"); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @printf(ptr {}, ptr {})", r,f,v)); }
    fn printf(&mut self,fmt:&str,ty:&str,val:&str){ let f=self.string(fmt); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @printf(ptr {}, {} {})", r,f,ty,val)); }
    fn print_value(&mut self,ty:&Type,v:&str){ match ty { Type::I32|Type::I8|Type::I16|Type::U8|Type::U16|Type::U32=>self.printf("%d","i32",v), Type::I64|Type::U64|Type::Usize|Type::Isize=>self.printf("%lld","i64",v), Type::Str|Type::Ptr(_)=>self.printf("%s","ptr",v), Type::Bool=>{ let t=self.string("true"); let f=self.string("false"); let r=self.fresh("%t"); self.line(format!("{} = select i1 {}, ptr {}, ptr {}", r,v,t,f)); self.printf("%s","ptr",&r); } Type::Opt(inner)=>self.print_value(inner,v), _=>self.printf("%lld","i64",v) } }
    fn print_var(&mut self,name:&str,span:Span)->Result<(),Diag>{ let (ty,ptr)=self.lookup(name,span)?; let v=self.load(&ty,&ptr); self.print_value(&ty,&v); Ok(()) }
    fn print_expr(&mut self,e:&Expr)->Result<(),Diag>{
        match e {
            Expr::Str(parts,_)=>{ let has_interp=parts.iter().any(|p|matches!(p,Part::Var(..))); if has_interp { for p in parts { match p { Part::Lit(s)=>self.print_lit(s), Part::Var(name,start,end)=>self.print_var(name,Span{start:*start,end:*end})? } } return Ok(()); } let (_,v)=self.eval(e,Some(Type::Str))?; self.print_value(&Type::Str,&v); }
            Expr::Var(name,span)=>self.print_var(name,*span)?,
            Expr::Int(n,span)=>{ if i64::try_from(*n).is_err(){ return Err(Diag::new("E103","number out of range for `i64`",*span)); } self.print_lit(&n.to_string()); }
            Expr::Bool(b,_)=>self.print_lit(&b.to_string()),
            _=>{ let (ty,v)=self.eval(e,None)?; self.print_value(&ty,&v); }
        }
        Ok(())
    }

    fn emit_stmt(&mut self,s:&Stmt)->Result<(),Diag>{
        if self.terminated { return Ok(()); }
        match s {
            Stmt::Let{ty,name,span,value}=>{ let v=self.value(value,ty)?; let ptr=self.alloca(ty); self.store(ty,&v,&ptr); self.define(name.clone(),ty.clone(),ptr,*span)?; }
            Stmt::Assign{name,span,op,value}=>{ let (ty,ptr)=self.lookup(name,*span)?; let v=match op { AssignOp::Assign=>self.value(value,&ty)?, _=>{ let cur=self.load(&ty,&ptr); let rhs=self.value(value,&ty)?; let instr=match op{AssignOp::Add=>"add",AssignOp::Sub=>"sub",AssignOp::Mul=>"mul",AssignOp::Div=> if is_unsigned(&ty){"udiv"} else {"sdiv"},AssignOp::Mod=> if is_unsigned(&ty){"urem"} else {"srem"},_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = {} {} {}, {}", out,instr,llvm(&ty),cur,rhs)); out } }; self.store(&ty,&v,&ptr); }
            Stmt::AssignTarget{target,value}=>{ let (ty,ptr)=self.eval_lvalue(target)?; let v=self.value(value,&ty)?; self.store(&ty,&v,&ptr); }
            Stmt::Print{args,newline}=>{ for a in args { self.print_expr(a)?; } if *newline { self.print_lit("\n"); } }
            Stmt::Return(expr,span)=>{ let cur_ret=self.funcs.get("__current__").map(|s|s.ret.clone()).unwrap_or(Type::Void); match (cur_ret, expr) { (Type::Void,None)=>{ self.line("ret void".into()); self.terminated=true; } (Type::Void,Some(e))=>return Err(Diag::new("E102","void function should not return a value", e.span())), (want,Some(e))=>{ let v=self.value(e,&want)?; self.line(format!("ret {} {}", llvm(&want), v)); self.terminated=true; } (want,None)=>return Err(Diag::new("E107", format!("expected a `{}` return value", want.name()), *span)) } }
            Stmt::If{cond,then_body,else_body}=>{ let cond_v=self.value(cond,&Type::Bool)?; let then_l=self.fresh("then"); let else_l=self.fresh("else"); let end_l=self.fresh("ifend"); let has_else=!else_body.is_empty(); self.cond_br(&cond_v,&then_l, if has_else{&else_l}else{&end_l}); self.label(&then_l); self.push_scope(); for st in then_body { self.emit_stmt(st)?; } self.pop_scope(); let then_term=self.terminated; self.br(&end_l); let mut else_term=false; if has_else { self.label(&else_l); self.push_scope(); for st in else_body { self.emit_stmt(st)?; } self.pop_scope(); else_term=self.terminated; self.br(&end_l); } if has_else && then_term && else_term { self.terminated=true; } else { self.label(&end_l); } }
            Stmt::While{cond,body}=>{ let cond_l=self.fresh("while.cond"); let body_l=self.fresh("while.body"); let end_l=self.fresh("while.end"); self.br(&cond_l); self.label(&cond_l); let cv=self.value(cond,&Type::Bool)?; self.cond_br(&cv,&body_l,&end_l); self.label(&body_l); self.push_scope(); self.loop_stack.push((end_l.clone(),cond_l.clone())); for st in body { self.emit_stmt(st)?; } self.loop_stack.pop(); self.pop_scope(); self.br(&cond_l); self.label(&end_l); }
            Stmt::For{init,cond,step,body}=>{ self.push_scope(); self.emit_stmt(init)?; let cond_l=self.fresh("for.cond"); let body_l=self.fresh("for.body"); let step_l=self.fresh("for.step"); let end_l=self.fresh("for.end"); self.br(&cond_l); self.label(&cond_l); let cv=self.value(cond,&Type::Bool)?; self.cond_br(&cv,&body_l,&end_l); self.label(&body_l); self.push_scope(); self.loop_stack.push((end_l.clone(),step_l.clone())); for st in body { self.emit_stmt(st)?; } self.loop_stack.pop(); self.pop_scope(); self.br(&step_l); self.label(&step_l); self.emit_stmt(step)?; self.br(&cond_l); self.label(&end_l); self.pop_scope(); }
            Stmt::Break(span)=>{ let (brk,_) = self.loop_stack.last().cloned().ok_or_else(|| Diag::new("E010","`break` outside of loop", *span))?; self.br(&brk); }
            Stmt::Continue(span)=>{ let (_,cont) = self.loop_stack.last().cloned().ok_or_else(|| Diag::new("E010","`continue` outside of loop", *span))?; self.br(&cont); }
            Stmt::ExprStmt(e)=>{ match e { Expr::Call{name,args,span}=>{ self.eval_call(name,args,*span,None)?; } _=>return Err(Diag::new("E010","expression statement is not supported", e.span())) } }
        }
        Ok(())
    }

    fn emit_func(&mut self,f:&Func)->Result<String,Diag>{
        self.body.clear(); self.scopes.clear(); self.loop_stack.clear(); self.terminated=false; self.push_scope();
        self.funcs.insert("__current__".into(), FnSig{params:f.params.iter().map(|p|p.ty.clone()).collect(), ret:f.ret.clone()});
        for p in &f.params { let ptr=self.alloca(&p.ty); self.store(&p.ty, &format!("%arg_{}", p.name), &ptr); self.define(p.name.clone(), p.ty.clone(), ptr, p.span)?; }
        for st in &f.body { self.emit_stmt(st)?; }
        if !self.terminated { if f.ret==Type::Void { self.line("ret void".into()); } else { return Err(Diag::new("E107", format!("`{}` must end with `return`", f.name), f.span)); } }
        let mut sig=format!("define {} @{}(", llvm(&f.ret), f.name);
        for (i,p) in f.params.iter().enumerate(){ if i>0 { sig.push_str(", "); } sig.push_str(&format!("{} %arg_{}", llvm(&p.ty), p.name)); }
        sig.push_str(") {\nentry:\n"); sig.push_str(&self.body); sig.push_str("}\n"); Ok(sig)
    }
}

pub fn generate(prog:&Program, triple:&str)->Result<String,Diag>{
    let mut g=Gen::default();
    for s in &prog.structs { g.structs.insert(s.name.clone(), StructInfo{ name:s.name.clone(), fields:s.fields.iter().map(|f|(f.name.clone(),f.ty.clone())).collect() }); }
    for f in &prog.funcs { if g.funcs.contains_key(&f.name) { return Err(Diag::new("E106", format!("function `{}` already exists", f.name), f.span)); } g.funcs.insert(f.name.clone(), FnSig{params:f.params.iter().map(|p|p.ty.clone()).collect(), ret:f.ret.clone()}); }
    let mut funcs_ir=String::new(); for f in &prog.funcs { funcs_ir.push_str(&g.emit_func(f)?); funcs_ir.push('\n'); }
    let mut out=String::new(); out.push_str(&format!("target triple = \"{}\"\n", triple)); out.push_str(&g.globals); out.push_str("\ndeclare i32 @printf(ptr, ...)\n\n"); out.push_str(&funcs_ir); Ok(out)
}
