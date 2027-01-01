use std::collections::{HashMap, HashSet};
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
        Type::Err(inner) => llvm(inner),
        Type::App(_, _) => "ptr".into(),
    }
}
fn is_int(ty:&Type)->bool{ ty.is_int() }
fn is_unsigned(ty:&Type)->bool{ matches!(ty, Type::U8|Type::U16|Type::U32|Type::U64|Type::Usize) }
fn align_of(ty:&Type)->usize{
    match ty {
        Type::I8|Type::U8|Type::Bool => 1,
        Type::I16|Type::U16 => 2,
        Type::I32|Type::U32 => 4,
        Type::I64|Type::U64|Type::Isize|Type::Usize|Type::Str|Type::Ptr(_)|Type::Array(_,_)|Type::Slice(_)|Type::Struct(_) => 8,
        Type::Opt(inner) => align_of(inner),
        Type::Err(_) => 8,
        Type::App(_, _) => 8,
        Type::Void => 1,
    }
}
fn type_mangle(ty:&Type)->String{
    match ty {
        Type::I32=>"i32".into(), Type::I64=>"i64".into(), Type::I8=>"i8".into(), Type::I16=>"i16".into(),
        Type::U8=>"u8".into(), Type::U16=>"u16".into(), Type::U32=>"u32".into(), Type::U64=>"u64".into(),
        Type::Usize=>"usize".into(), Type::Isize=>"isize".into(), Type::Bool=>"bool".into(), Type::Str=>"str".into(),
        Type::Void=>"void".into(),
        Type::Ptr(inner)=>format!("ptr_{}", type_mangle(inner)),
        Type::Opt(inner)=>format!("opt_{}", type_mangle(inner)),
        Type::Err(inner)=>format!("err_{}", type_mangle(inner)),
        Type::Array(n,inner)=>format!("arr{}_{}", n, type_mangle(inner)),
        Type::Slice(inner)=>format!("slice_{}", type_mangle(inner)),
        Type::Struct(n)=>n.chars().map(|c| if c.is_ascii_alphanumeric() || c=='_' { c } else { '_' }).collect(),
        Type::App(base,args)=>format!("{}${}", base, args.iter().map(type_mangle).collect::<Vec<_>>().join("$")),
    }
}

#[derive(Clone)]
struct FnSig { params: Vec<Type>, ret: Type }
#[derive(Clone)]
struct StructInfo { fields: Vec<(String, Type)>, name: String }
impl StructInfo {
    fn field_index(&self, name:&str)->Option<(usize,Type)>{ self.fields.iter().enumerate().find(|(_, (n,_))| n==name).map(|(i,(_,t))| (i,t.clone())) }
    fn llvm_name(&self)->String{ format!("%struct.{}", self.name) }
}

#[derive(Clone)]
struct EnumInfo { variants: HashMap<String,(i64, Option<Type>)>, has_payload: bool, max_payload_size: usize, max_payload_align: usize }

#[derive(Default)]
struct Gen {
    globals: String,
    body: String,
    scopes: Vec<HashMap<String,(Type,String,bool)>>, // name -> (type, ptr, is_ptr_slot)
    funcs: HashMap<String,FnSig>,
    structs: HashMap<String,StructInfo>,
    uses: Vec<crate::parser::UseDecl>,
    n: usize,
    loop_stack: Vec<(String,String)>, // (break_label, continue_label)
    terminated: bool,
    defers: Vec<Vec<Stmt>>,
    // Marks defer scopes that are loop boundaries. break/continue emit defers
    // for scopes above the nearest boundary but do not cross it.
    loop_defer_boundaries: Vec<usize>,
    freestanding: bool,
    generic_funcs: HashMap<String, Func>,
    struct_templates: HashMap<String, crate::parser::StructDef>,
    struct_instances: HashMap<String, String>,
    struct_key_args: HashMap<String, (String, Vec<Type>)>,
    struct_resolving: HashSet<String>,
    func_instances: HashMap<String, String>,
    pending_funcs: Vec<Func>,
    enums: HashMap<String, crate::parser::EnumDef>,
    enum_infos: HashMap<String, EnumInfo>,
    obf_strings: bool,
    obf_key: u8,
    obf_bufs: Vec<(String, usize)>,
}

impl Gen {
    fn is_enum(&self, name:&str)->bool{ self.enums.contains_key(name) }
    fn enum_has_payload(&self, name:&str)->bool{ self.enum_infos.get(name).map(|e| e.has_payload).unwrap_or(false) }
    fn enum_variant_info(&self, enum_name:&str, variant:&str, span:Span)->Result<(i64, Option<Type>),Diag>{
        let e=self.enum_infos.get(enum_name).ok_or_else(|| Diag::new("E101", format!("unknown enum `{}`", enum_name), span))?;
        e.variants.get(variant).cloned().ok_or_else(|| Diag::new("E102", format!("enum `{}` has no variant `{}`", enum_name, variant), span))
    }
    fn enum_variant_value(&self, enum_name:&str, variant:&str, span:Span)->Result<i64,Diag>{
        Ok(self.enum_variant_info(enum_name,variant,span)?.0)
    }
    fn enum_llvm_name(&self, name:&str)->String{ format!("%enum.{}", name.replace('.', "_")) }
    fn store_payload_into_enum(&mut self, enum_name:&str, agg:&str, payload_ty:&Type, payload_val:&str) -> String {
        // agg is {i32, [N x i8]} value; store payload into field 1
        let ety = self.enum_llvm_type(enum_name);
        let tmp = self.fresh("%v"); self.line(format!("{} = alloca {}", tmp, ety));
        self.line(format!("store {} {}, ptr {}", ety, agg, tmp));
        let slot = self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 1", slot, ety, tmp));
        let pty = self.abi_type(payload_ty);
        self.line(format!("store {} {}, ptr {}", pty, payload_val, slot));
        let out = self.fresh("%t"); self.line(format!("{} = load {}, ptr {}", out, ety, tmp));
        out
    }
    fn load_payload_from_enum(&mut self, enum_name:&str, agg_val:&str, payload_ty:&Type) -> String {
        let ety = self.enum_llvm_type(enum_name);
        let tmp = self.fresh("%v"); self.line(format!("{} = alloca {}", tmp, ety));
        self.line(format!("store {} {}, ptr {}", ety, agg_val, tmp));
        let slot = self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 1", slot, ety, tmp));
        let pty = self.abi_type(payload_ty);
        let out = self.fresh("%t"); self.line(format!("{} = load {}, ptr {}", out, pty, slot));
        out
    }
    fn normalize_type_name(&self, ty:&Type)->Type{
        match ty {
            Type::Struct(n) if self.is_enum(n) && !self.enum_has_payload(n)=>Type::I32,
            Type::Ptr(i)=>Type::Ptr(Box::new(self.normalize_type_name(i))),
            Type::Opt(i)=>Type::Opt(Box::new(self.normalize_type_name(i))),
            Type::Err(i)=>Type::Err(Box::new(self.normalize_type_name(i))),
            Type::Array(n,i)=>Type::Array(*n,Box::new(self.normalize_type_name(i))),
            Type::Slice(i)=>Type::Slice(Box::new(self.normalize_type_name(i))),
            _=>ty.clone(),
        }
    }
    fn fresh(&mut self,p:&str)->String{ self.n+=1; format!("{}{}",p,self.n) }
    fn line(&mut self,s:String){ if self.terminated {return;} self.body.push_str("  "); self.body.push_str(&s); self.body.push('\n'); }
    fn label(&mut self,name:&str){ self.body.push_str(&format!("{}:\n",name)); self.terminated=false; }
    fn br(&mut self,l:&str){ if self.terminated {return;} self.line(format!("br label %{}",l)); self.terminated=true; }
    fn cond_br(&mut self,c:&str,t:&str,e:&str){ if self.terminated {return;} self.line(format!("br i1 {}, label %{}, label %{}",c,t,e)); self.terminated=true; }
    fn push_scope(&mut self){ self.scopes.push(HashMap::new()); self.defers.push(Vec::new()); }
    fn pop_scope(&mut self){ self.scopes.pop(); self.defers.pop(); }
    fn emit_scope_defers(&mut self) -> Result<(), Diag> {
        if let Some(scope) = self.defers.last().cloned() {
            for s in scope.iter().rev() { self.emit_defer_stmt(s)?; }
        }
        Ok(())
    }
    fn pop_scope_with_defers(&mut self) -> Result<(), Diag> {
        if !self.terminated { self.emit_scope_defers()?; }
        self.pop_scope();
        Ok(())
    }
    fn push_loop_boundary(&mut self){ self.loop_defer_boundaries.push(self.defers.len().saturating_sub(1)); }
    fn pop_loop_boundary(&mut self){ self.loop_defer_boundaries.pop(); }
    fn emit_defers_to_loop_boundary(&mut self) -> Result<(), Diag> {
        let boundary = self.loop_defer_boundaries.last().copied().unwrap_or(0);
        let mut all: Vec<Stmt> = Vec::new();
        for scope in self.defers[boundary..].iter().rev() { for s in scope.iter().rev() { all.push(s.clone()); } }
        for s in all { self.emit_defer_stmt(&s)?; }
        Ok(())
    }
    fn define(&mut self,name:String,ty:Type,ptr:String,span:Span)->Result<(),Diag>{
        self.define_vol(name,ty,ptr,false,span)
    }
    fn define_vol(&mut self,name:String,ty:Type,ptr:String,vol:bool,span:Span)->Result<(),Diag>{
        let sc=self.scopes.last_mut().unwrap();
        if sc.contains_key(&name) { return Err(Diag::new("E106", format!("variable `{}` already exists", name), span).with_help("use a different variable name or assign to the existing variable")); }
        sc.insert(name,(ty,ptr,vol)); Ok(())
    }
    fn lookup(&self,name:&str,span:Span)->Result<(Type,String),Diag>{
        for sc in self.scopes.iter().rev(){ if let Some((t,p,_))=sc.get(name){ return Ok((t.clone(),p.clone())); } }
        Err(Diag::new("E101", format!("undeclared variable `{}`", name), span).with_help("declare it with `let name = ...` or check the spelling"))
    }
    fn is_volatile(&self,name:&str)->bool{
        for sc in self.scopes.iter().rev(){ if let Some((_,_,v))=sc.get(name){ return *v; } }
        false
    }

    fn string(&mut self,s:&str)->String{
        let name=self.fresh("@.s");
        let mut bytes: Vec<u8> = s.as_bytes().to_vec();
        bytes.push(0);
        if self.obf_strings {
            let key = self.obf_key;
            let mut data=String::new();
            for &b in bytes.iter() {
                let e = b ^ key;
                if (32..127).contains(&e) && e!=b'"' && e!=b'\\' { data.push(e as char); } else { data.push_str(&format!("\\{:02X}", e)); }
            }
            self.globals.push_str(&format!("{} = private unnamed_addr constant [{} x i8] c\"{}\"\n", name, bytes.len(), data));
            // decrypt to stack
            let arr_t = format!("[{} x i8]", bytes.len());
            let sp = self.fresh("%t");
            self.line(format!("{} = alloca {}, align 1", sp, arr_t));
            let i_ptr = self.fresh("%t");
            self.line(format!("{} = alloca i64, align 8", i_ptr));
            self.line(format!("store i64 0, ptr {}", i_ptr));
            let lcond=self.fresh("obf.cond"); let lbody=self.fresh("obf.body"); let linc=self.fresh("obf.inc"); let lend=self.fresh("obf.end");
            self.line(format!("br label %{}", lcond));
            self.line(format!("{}:", lcond));
            let iv = self.fresh("%t"); self.line(format!("{} = load i64, ptr {}", iv, i_ptr));
            let cmp = self.fresh("%t"); self.line(format!("{} = icmp slt i64 {}, {}", cmp, iv, bytes.len()));
            self.line(format!("br i1 {}, label %{}, label %{}", cmp, lbody, lend));
            self.line(format!("{}:", lbody));
            let gptr = self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, i64 {}", gptr, arr_t, name, iv));
            let b = self.fresh("%t"); self.line(format!("{} = load i8, ptr {}", b, gptr));
            let x = self.fresh("%t"); self.line(format!("{} = xor i8 {}, {}", x, b, key));
            let dptr = self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, i64 {}", dptr, arr_t, sp, iv));
            self.line(format!("store i8 {}, ptr {}", x, dptr));
            self.line(format!("br label %{}", linc));
            self.line(format!("{}:", linc));
            let iv2 = self.fresh("%t"); self.line(format!("{} = load i64, ptr {}", iv2, i_ptr));
            let nv = self.fresh("%t"); self.line(format!("{} = add i64 {}, 1", nv, iv2));
            self.line(format!("store i64 {}, ptr {}", nv, i_ptr));
            self.line(format!("br label %{}", lcond));
            self.line(format!("{}:", lend));
            let p = self.fresh("%t");
            self.line(format!("{} = getelementptr {}, ptr {}, i64 0, i64 0", p, arr_t, sp));
            self.obf_bufs.push((sp.clone(), bytes.len()));
            return p;
        }
        let mut data=String::new();
        for &b in bytes.iter(){ if (32..127).contains(&b) && b!=b'"' && b!=b'\\' { data.push(b as char); } else { data.push_str(&format!("\\{:02X}", b)); } }
        self.globals.push_str(&format!("{} = private unnamed_addr constant [{} x i8] c\"{}\"\n", name, bytes.len(), data));
        name
    }

    fn obf_checkpoint(&self) -> usize { self.obf_bufs.len() }
    fn emit_obf_wipes_since(&mut self, start: usize) {
        if !self.obf_strings { self.obf_bufs.truncate(start); return; }
        let bufs: Vec<(String, usize)> = self.obf_bufs.drain(start..).collect();
        for (ptr, len) in bufs {
            let p = self.fresh("%t");
            self.line(format!("{} = getelementptr [{} x i8], ptr {}, i64 0, i64 0", p, len, ptr));
            self.line(format!("call void @llvm.memset.p0.i64(ptr {}, i8 0, i64 {}, i1 false)", p, len));
        }
    }
    fn emit_obf_wipes(&mut self) { self.emit_obf_wipes_since(0); }

    fn string_plain(&mut self,s:&str)->String{
        let name=self.fresh("@.s"); let mut data=String::new();
        for &b in s.as_bytes(){ if (32..127).contains(&b) && b!=b'"' && b!=b'\\' { data.push(b as char); } else { data.push_str(&format!("\\{:02X}", b)); } }
        self.globals.push_str(&format!("{} = private unnamed_addr constant [{} x i8] c\"{}\\00\"\n", name, s.len()+1, data));
        name
    }
    fn load(&mut self,ty:&Type,ptr:&str)->String{ self.load_maybe(ty,ptr,false) }
    fn load_maybe(&mut self,ty:&Type,ptr:&str,vol:bool)->String{ let r=self.fresh("%t"); let t=self.llvm_for_alloca(ty); if vol { self.line(format!("{} = load volatile {}, ptr {}", r, t, ptr)); } else { self.line(format!("{} = load {}, ptr {}", r, t, ptr)); } r }
    fn store(&mut self,ty:&Type,val:&str,ptr:&str){ self.store_maybe(ty,val,ptr,false) }
    fn store_maybe(&mut self,ty:&Type,val:&str,ptr:&str,vol:bool){ let t=self.llvm_for_alloca(ty); if vol { self.line(format!("store volatile {} {}, ptr {}", t, val, ptr)); } else { self.line(format!("store {} {}, ptr {}", t, val, ptr)); } }
    fn llvm_layout(&self, ty:&Type)->String{
        match ty {
            Type::Struct(n) if self.is_enum(n) && !self.enum_has_payload(n)=>"i32".into(),
            Type::Struct(n) if self.is_enum(n)=>self.enum_llvm_type(n),
            Type::Struct(n)=>self.struct_llvm_type(n),
            Type::App(base,args)=>{ let k=self.app_struct_key(base,args); self.struct_llvm_type(&k) },
            Type::Array(n,inner)=>format!("[{} x {}]", n, self.llvm_layout(inner)),
            _=>llvm(ty)
        }
    }
    fn struct_llvm_type(&self, name:&str)->String{
        if let Some(si)=self.structs.get(name){ let fields:Vec<String>=si.fields.iter().map(|(_,t)| self.llvm_layout(t)).collect(); format!("{{ {} }}", fields.join(", ")) } else { "ptr".into() }
    }
    fn struct_key_for_type(&self, ty:&Type)->Option<String>{
        match ty {
            Type::Struct(n)=>Some(n.clone()),
            Type::App(base,args)=>Some(self.app_struct_key(base,args)),
            _=>None,
        }
    }
    fn app_struct_key(&self, base:&str, args:&[Type])->String{
        format!("{}${}", base, args.iter().map(|a| self.mangle_resolved(a)).collect::<Vec<_>>().join("$"))
    }
    fn mangle_resolved(&self, ty:&Type)->String{
        match ty {
            Type::App(base,args)=>self.app_struct_key(base,args),
            Type::Ptr(i)=>format!("ptr_{}", self.mangle_resolved(i)),
            Type::Opt(i)=>format!("opt_{}", self.mangle_resolved(i)),
            Type::Err(i)=>format!("err_{}", self.mangle_resolved(i)),
            Type::Array(n,i)=>format!("arr{}_{}", n, self.mangle_resolved(i)),
            Type::Slice(i)=>format!("slice_{}", self.mangle_resolved(i)),
            _=>type_mangle(ty),
        }
    }
    fn enum_llvm_type(&self, name:&str)->String{
        let (sz, _al) = self.enum_payload_layout(name);
        if sz == 0 { "{ i32 }".into() } else { format!("{{ i32, [{} x i8] }}", sz) }
    }
    fn enum_payload_layout(&self, name:&str)->(usize,usize){
        if let Some(e)=self.enum_infos.get(name) {
            if e.has_payload { return (e.max_payload_size.max(1), e.max_payload_align.max(4)); }
        }
        (0,4)
    }
    fn llvm_for_alloca(&self, ty:&Type)->String{
        match ty {
            Type::Struct(n) if self.is_enum(n) && !self.enum_has_payload(n)=>"i32".into(),
            Type::Struct(n) if self.is_enum(n)=>self.enum_llvm_type(n),
            Type::Struct(n)=>self.struct_llvm_type(n),
            Type::App(base,args)=>{ let k=self.app_struct_key(base,args); self.struct_llvm_type(&k) },
            Type::Array(n,inner)=>format!("[{} x {}]", n, self.llvm_layout(inner)),
            _=>llvm(ty)
        }
    }
    fn abi_type(&self, ty:&Type)->String{
        match ty {
            Type::Struct(n) if self.is_enum(n) && !self.enum_has_payload(n)=>"i32".into(),
            Type::Struct(n) if self.is_enum(n)=>self.enum_llvm_type(n),
            Type::Struct(n)=>self.struct_llvm_type(n),
            Type::App(base,args)=>{ let k=self.app_struct_key(base,args); self.struct_llvm_type(&k) },
            Type::Void=>"void".into(),
            Type::Err(inner)=>self.err_result_llvm(inner),
            _=>llvm(ty)
        }
    }
    fn err_result_llvm(&self, inner:&Type)->String{
        if *inner==Type::Void { "{ i1, i32, ptr }".into() } else { format!("{{ i1, {}, i32, ptr }}", self.abi_type(inner)) }
    }
    fn alloca(&mut self,ty:&Type)->String{ let p=self.fresh("%v"); let t=self.llvm_for_alloca(ty); self.line(format!("{} = alloca {}", p, t)); p }

    fn subst_type(ty:&Type, map:&HashMap<String,Type>)->Type{
        match ty {
            Type::Struct(n)=>map.get(n).cloned().unwrap_or_else(|| ty.clone()),
            Type::Ptr(i)=>Type::Ptr(Box::new(Self::subst_type(i,map))),
            Type::Opt(i)=>Type::Opt(Box::new(Self::subst_type(i,map))),
            Type::Err(i)=>Type::Err(Box::new(Self::subst_type(i,map))),
            Type::Array(n,i)=>Type::Array(*n,Box::new(Self::subst_type(i,map))),
            Type::Slice(i)=>Type::Slice(Box::new(Self::subst_type(i,map))),
            Type::App(base,args)=>Type::App(base.clone(), args.iter().map(|a| Self::subst_type(a,map)).collect()),
            _=>ty.clone(),
        }
    }
    fn unify_pattern(&self, pattern:&Type, actual:&Type, params:&[String], map:&mut HashMap<String,Type>, span:Span)->Result<(),Diag>{
        match pattern {
            Type::Struct(n) if params.contains(n) => {
                if let Some(prev)=map.get(n) {
                    if prev != actual {
                        return Err(Diag::new("E130", format!("generic parameter `{}` inferred as both `{}` and `{}`", n, prev.name(), actual.name()), span)
                            .with_help("use explicit type arguments if the types are intentional"));
                    }
                } else {
                    map.insert(n.clone(), actual.clone());
                }
                Ok(())
            }
            Type::Ptr(p)=>match actual { Type::Ptr(a)=>self.unify_pattern(p,a,params,map,span), _=>Ok(()) },
            Type::Opt(p)=>match actual { Type::Opt(a)=>self.unify_pattern(p,a,params,map,span), _=>Ok(()) },
            Type::Err(p)=>match actual { Type::Err(a)=>self.unify_pattern(p,a,params,map,span), _=>Ok(()) },
            Type::Slice(p)=>match actual { Type::Slice(a)=>self.unify_pattern(p,a,params,map,span), _=>Ok(()) },
            Type::Array(n,p)=>match actual { Type::Array(m,a) if n==m=>self.unify_pattern(p,a,params,map,span), _=>Ok(()) },
            Type::App(b,args)=>{
                let actual_parts: Option<(String, Vec<Type>)> = match actual {
                    Type::App(ab,aargs)=>(ab==b).then(|| (ab.clone(), aargs.clone())),
                    Type::Struct(key)=>self.struct_key_args.get(key).and_then(|(ab,aargs)| (ab==b).then(|| (ab.clone(), aargs.clone()))),
                    _=>None,
                };
                if let Some((_, aargs)) = actual_parts {
                    if args.len()==aargs.len() {
                        for (p,a) in args.iter().zip(aargs.iter()) { self.unify_pattern(p,a,params,map,span)?; }
                    }
                }
                Ok(())
            },
            _=>Ok(()),
        }
    }
    fn literal_default_type(e:&Expr)->Option<Type>{
        match e {
            Expr::Int(..)=>Some(Type::I32),
            Expr::Bool(..)=>Some(Type::Bool),
            Expr::Char(..)=>Some(Type::U8),
            Expr::Str(..)=>Some(Type::Str),
            Expr::Group(inner,_)=>Self::literal_default_type(inner),
            Expr::Unary{op:UnOp::Neg,expr,..}=>Self::literal_default_type(expr),
            _=>None,
        }
    }
    fn infer_generic_map(&mut self, gf:&Func, explicit:&[Type], args:&[Expr], hint:&Option<Type>, span:Span)->Result<HashMap<String,Type>,Diag>{
        if !explicit.is_empty() && explicit.len()!=gf.type_params.len() {
            return Err(Diag::new("E131", format!("function `{}` expects {} type argument(s), found {}", gf.name, gf.type_params.len(), explicit.len()), span)
                .with_help(format!("write `{}<{}>(...)` with the right number of type arguments", gf.name, gf.type_params.join(", "))));
        }
        let mut map=HashMap::new();
        if !explicit.is_empty() {
            for (p,t) in gf.type_params.iter().zip(explicit.iter()) { map.insert(p.clone(), t.clone()); }
        }
        if let Some(h)=hint {
            self.unify_pattern(&gf.ret,h,&gf.type_params,&mut map,span)?;
        }
        for (p,arg) in gf.params.iter().zip(args.iter()) {
            if let Some(actual)=self.expr_type(arg)? {
                self.unify_pattern(&p.ty,&actual,&gf.type_params,&mut map,span)?;
            } else if let Type::Struct(n)=&p.ty {
                if gf.type_params.contains(n) && !map.contains_key(n) {
                    if let Some(dt)=Self::literal_default_type(arg) { map.insert(n.clone(),dt); }
                }
            }
        }
        for tp in &gf.type_params {
            if !map.contains_key(tp) {
                return Err(Diag::new("E130", format!("cannot infer generic type parameter `{}` for `{}`", tp, gf.name), span)
                    .with_help(format!("provide it explicitly, e.g. `{}<...>(...)`", gf.name)));
            }
        }
        Ok(map)
    }
    fn rewrite_type(&mut self, ty:&Type, map:&HashMap<String,Type>)->Result<Type,Diag>{
        let sub=Self::subst_type(ty,map);
        self.resolve_type(&sub)
    }
    fn resolve_type(&mut self, ty:&Type)->Result<Type,Diag>{
        match ty {
            Type::Struct(n) if self.is_enum(n) && !self.enum_has_payload(n)=>Ok(Type::I32),
            Type::App(base,args)=>{
                let mut rargs=Vec::new();
                for a in args { rargs.push(self.resolve_type(a)?); }
                let key=self.instantiate_struct(base,&rargs)?;
                Ok(Type::Struct(key))
            }
            Type::Ptr(i)=>Ok(Type::Ptr(Box::new(self.resolve_type(i)?))),
            Type::Opt(i)=>Ok(Type::Opt(Box::new(self.resolve_type(i)?))),
            Type::Err(i)=>Ok(Type::Err(Box::new(self.resolve_type(i)?))),
            Type::Array(n,i)=>Ok(Type::Array(*n,Box::new(self.resolve_type(i)?))),
            Type::Slice(i)=>Ok(Type::Slice(Box::new(self.resolve_type(i)?))),
            _=>Ok(ty.clone()),
        }
    }
    fn resolve_type_preview(&self, ty:&Type)->Type{
        match ty {
            Type::App(base,args)=>{
                let rargs:Vec<Type>=args.iter().map(|a| self.resolve_type_preview(a)).collect();
                Type::Struct(self.app_struct_key(base,&rargs))
            }
            Type::Ptr(i)=>Type::Ptr(Box::new(self.resolve_type_preview(i))),
            Type::Opt(i)=>Type::Opt(Box::new(self.resolve_type_preview(i))),
            Type::Err(i)=>Type::Err(Box::new(self.resolve_type_preview(i))),
            Type::Array(n,i)=>Type::Array(*n,Box::new(self.resolve_type_preview(i))),
            Type::Slice(i)=>Type::Slice(Box::new(self.resolve_type_preview(i))),
            _=>ty.clone(),
        }
    }
    fn preview_type(&self, ty:&Type, map:&HashMap<String,Type>)->Type{
        let sub=Self::subst_type(ty,map);
        self.resolve_type_preview(&sub)
    }
    fn instantiate_struct(&mut self, base:&str, args:&[Type])->Result<String,Diag>{
        let tmpl=self.struct_templates.get(base).cloned().ok_or_else(|| {
            if self.structs.contains_key(base) {
                Diag::new("E131", format!("struct `{}` is not generic", base), Span{start:0,end:0})
            } else {
                Diag::new("E101", format!("unknown struct `{}`", base), Span{start:0,end:0})
            }
        })?;
        if tmpl.type_params.len()!=args.len() {
            return Err(Diag::new("E131", format!("struct `{}` expects {} type argument(s), found {}", base, tmpl.type_params.len(), args.len()), tmpl.span)
                .with_help(format!("write `{}<{}>`", base, tmpl.type_params.join(", "))));
        }
        let key=self.app_struct_key(base,args);
        if self.struct_instances.contains_key(&key) || self.structs.contains_key(&key) {
            return Ok(key);
        }
        if !self.struct_resolving.insert(key.clone()) {
            return Err(Diag::new("E133", format!("recursive generic struct `{}` is not supported yet", base), tmpl.span)
                .with_help("use a raw pointer and a concrete struct instead"));
        }
        let mut map=HashMap::new();
        for (p,a) in tmpl.type_params.iter().zip(args.iter()) { map.insert(p.clone(),a.clone()); }
        let mut fields=Vec::new();
        for f in &tmpl.fields {
            let ty=self.rewrite_type(&f.ty,&map)?;
            fields.push((f.name.clone(),ty));
        }
        self.struct_resolving.remove(&key);
        self.structs.insert(key.clone(), StructInfo{name:key.clone(),fields});
        self.struct_instances.insert(key.clone(),key.clone());
        self.struct_key_args.insert(key.clone(),(base.to_string(),args.to_vec()));
        Ok(key)
    }
    fn rewrite_expr_types(&mut self, e:&Expr, map:&HashMap<String,Type>)->Result<Expr,Diag>{
        Ok(match e {
            Expr::Int(..)|Expr::Bool(..)|Expr::Char(..)|Expr::Str(..)|Expr::Var(..)|Expr::Null(..)|Expr::Zero(..)=>e.clone(),
            Expr::Group(inner,sp)=>Expr::Group(Box::new(self.rewrite_expr_types(inner,map)?),*sp),
            Expr::Unary{op,expr,span}=>Expr::Unary{op:*op,expr:Box::new(self.rewrite_expr_types(expr,map)?),span:*span},
            Expr::Binary{op,left,right,span}=>Expr::Binary{op:*op,left:Box::new(self.rewrite_expr_types(left,map)?),right:Box::new(self.rewrite_expr_types(right,map)?),span:*span},
            Expr::Call{name,type_args,args,span}=>{
                let mut targs=Vec::new();
                for t in type_args { targs.push(self.rewrite_type(t,map)?); }
                let mut rargs=Vec::new();
                for a in args { rargs.push(self.rewrite_expr_types(a,map)?); }
                Expr::Call{name:name.clone(),type_args:targs,args:rargs,span:*span}
            }
            Expr::Field{expr,field,span}=>Expr::Field{expr:Box::new(self.rewrite_expr_types(expr,map)?),field:field.clone(),span:*span},
            Expr::ArrowField{expr,field,span}=>Expr::ArrowField{expr:Box::new(self.rewrite_expr_types(expr,map)?),field:field.clone(),span:*span},
            Expr::Index{expr,index,span}=>Expr::Index{expr:Box::new(self.rewrite_expr_types(expr,map)?),index:Box::new(self.rewrite_expr_types(index,map)?),span:*span},
            Expr::Slice{expr,span}=>Expr::Slice{expr:Box::new(self.rewrite_expr_types(expr,map)?),span:*span},
            Expr::AddrOf(inner,span)=>Expr::AddrOf(Box::new(self.rewrite_expr_types(inner,map)?),*span),
            Expr::Deref(inner,span)=>Expr::Deref(Box::new(self.rewrite_expr_types(inner,map)?),*span),
            Expr::Cast{expr,ty,span}=>Expr::Cast{expr:Box::new(self.rewrite_expr_types(expr,map)?),ty:self.rewrite_type(ty,map)?,span:*span},
            Expr::SizeOf(ty,span)=>Expr::SizeOf(self.rewrite_type(ty,map)?,*span),
            Expr::AlignOf(ty,span)=>Expr::AlignOf(self.rewrite_type(ty,map)?,*span),
            Expr::StructLit{name,type_args,fields,span}=>{
                let mut rargs=Vec::new();
                for t in type_args { rargs.push(self.rewrite_type(t,map)?); }
                let mut rfields=Vec::new();
                for (n,v) in fields { rfields.push((n.clone(),self.rewrite_expr_types(v,map)?)); }
                if !rargs.is_empty() {
                    let key=self.instantiate_struct(name,&rargs).map_err(|d| Diag::new(d.code, d.msg, *span).with_help(d.help.unwrap_or_default()))?;
                    Expr::StructLit{name:key,type_args:Vec::new(),fields:rfields,span:*span}
                } else {
                    Expr::StructLit{name:name.clone(),type_args:Vec::new(),fields:rfields,span:*span}
                }
            }
        })
    }
    fn rewrite_stmt_types(&mut self, st:&Stmt, map:&HashMap<String,Type>)->Result<Stmt,Diag>{
        Ok(match st {
            Stmt::Let{ty,name,span,value,volatile}=>Stmt::Let{ty:self.rewrite_type(ty,map)?,name:name.clone(),span:*span,value:self.rewrite_expr_types(value,map)?,volatile:*volatile},
            Stmt::LetElse{ty,name,span,value,else_bind,else_body,else_span,volatile}=>{
                let mut eb=Vec::new(); for s in else_body { eb.push(self.rewrite_stmt_types(s,map)?); }
                Stmt::LetElse{ty:self.rewrite_type(ty,map)?,name:name.clone(),span:*span,value:self.rewrite_expr_types(value,map)?,else_bind:else_bind.clone(),else_body:eb,else_span:*else_span,volatile:*volatile}
            }
            Stmt::Assign{name,span,op,value}=>Stmt::Assign{name:name.clone(),span:*span,op:*op,value:self.rewrite_expr_types(value,map)?},
            Stmt::AssignTarget{target,value}=>Stmt::AssignTarget{target:self.rewrite_expr_types(target,map)?,value:self.rewrite_expr_types(value,map)?},
            Stmt::Print{args,newline}=>{ let mut ra=Vec::new(); for a in args { ra.push(self.rewrite_expr_types(a,map)?); } Stmt::Print{args:ra,newline:*newline} }
            Stmt::Return(e,span)=>Stmt::Return(match e { Some(x)=>Some(self.rewrite_expr_types(x,map)?), None=>None },*span),
            Stmt::CallElse{call,else_bind,else_body,else_span}=>{
                let mut eb=Vec::new(); for s in else_body { eb.push(self.rewrite_stmt_types(s,map)?); }
                Stmt::CallElse{call:self.rewrite_expr_types(call,map)?,else_bind:else_bind.clone(),else_body:eb,else_span:*else_span}
            }
            Stmt::If{cond,then_body,else_body}=>{
                let mut tb=Vec::new(); for s in then_body { tb.push(self.rewrite_stmt_types(s,map)?); }
                let mut eb=Vec::new(); for s in else_body { eb.push(self.rewrite_stmt_types(s,map)?); }
                Stmt::If{cond:self.rewrite_expr_types(cond,map)?,then_body:tb,else_body:eb}
            }
            Stmt::While{cond,body}=>{ let mut b=Vec::new(); for s in body { b.push(self.rewrite_stmt_types(s,map)?); } Stmt::While{cond:self.rewrite_expr_types(cond,map)?,body:b} }
            Stmt::For{init,cond,step,body}=>{
                let mut b=Vec::new(); for s in body { b.push(self.rewrite_stmt_types(s,map)?); }
                Stmt::For{init:Box::new(self.rewrite_stmt_types(init,map)?),cond:self.rewrite_expr_types(cond,map)?,step:Box::new(self.rewrite_stmt_types(step,map)?),body:b}
            }
            Stmt::Break(sp)=>Stmt::Break(*sp),
            Stmt::Continue(sp)=>Stmt::Continue(*sp),
            Stmt::Defer(inner)=>Stmt::Defer(Box::new(self.rewrite_stmt_types(inner,map)?)),
            Stmt::DeferBlock(body)=>{ let mut b=Vec::new(); for s in body { b.push(self.rewrite_stmt_types(s,map)?); } Stmt::DeferBlock(b) }
            Stmt::Write{target,value}=>Stmt::Write{target:self.rewrite_expr_types(target,map)?,value:self.rewrite_expr_types(value,map)?},
            Stmt::Fail(e,span)=>Stmt::Fail(self.rewrite_expr_types(e,map)?,*span),
            Stmt::Match{expr,arms,span}=>{
                let mut narms=Vec::new();
                for arm in arms {
                    let mut body=Vec::new(); for st in &arm.body { body.push(self.rewrite_stmt_types(st,map)?); }
                    narms.push(crate::parser::MatchArm{pattern:arm.pattern.clone(), body});
                }
                Stmt::Match{expr:self.rewrite_expr_types(expr,map)?, arms:narms, span:*span}
            }
            Stmt::ExprStmt(e)=>Stmt::ExprStmt(self.rewrite_expr_types(e,map)?),
        })
    }
    fn lower_func(&mut self, f:&Func, map:&HashMap<String,Type>)->Result<Func,Diag>{
        let mut params=Vec::new();
        for p in &f.params { params.push(crate::parser::Param{ty:self.rewrite_type(&p.ty,map)?,name:p.name.clone(),span:p.span}); }
        let ret=self.rewrite_type(&f.ret,map)?;
        let mut body=Vec::new();
        for st in &f.body { body.push(self.rewrite_stmt_types(st,map)?); }
        Ok(Func{name:f.name.clone(),type_params:Vec::new(),params,ret,body,span:f.span,no_mangle:f.no_mangle,section:f.section.clone()})
    }
    fn instantiate_func(&mut self, base:&str, map:&HashMap<String,Type>)->Result<String,Diag>{
        let gf=self.generic_funcs.get(base).cloned().ok_or_else(|| Diag::new("E101", format!("unknown generic function `{}`", base), Span{start:0,end:0}))?;
        let args:Vec<Type>=gf.type_params.iter().map(|p| map[p].clone()).collect();
        let name=format!("{}${}", base, args.iter().map(|a| self.mangle_resolved(a)).collect::<Vec<_>>().join("$"));
        if let Some(existing)=self.func_instances.get(&name) { return Ok(existing.clone()); }
        let mut inst=self.lower_func(&gf,map)?;
        inst.name=name.clone();
        self.funcs.insert(name.clone(), FnSig{params:inst.params.iter().map(|p|p.ty.clone()).collect(), ret:inst.ret.clone()});
        self.func_instances.insert(name.clone(), name.clone());
        self.pending_funcs.push(inst);
        Ok(name)
    }
    fn mismatch(want:&Type, got:&str, span:Span)->Diag{
        Diag::new("E102", format!("type mismatch: expected `{}`, found {}", want.name(), got), span)
            .with_help(format!("use a value of type `{}`, or adjust the declared type", want.name()))
    }
    fn int_fits(ty:&Type,n:i128)->bool{ match ty { Type::I32=>i32::try_from(n).is_ok(), Type::I64|Type::Isize|Type::Usize=>i64::try_from(n).is_ok(), Type::I8=>i8::try_from(n).is_ok(), Type::I16=>i16::try_from(n).is_ok(), Type::U8=>u8::try_from(n).is_ok(), Type::U16=>u16::try_from(n).is_ok(), Type::U32=>u32::try_from(n).is_ok(), Type::U64=>u64::try_from(n).is_ok(), _=>false } }
    fn int_literal(&self,n:i128,ty:&Type,span:Span)->Result<String,Diag>{ if !is_int(ty) { return Err(Self::mismatch(ty, "a number", span)); } if !Self::int_fits(ty,n){ return Err(Diag::new("E103", format!("number out of range for `{}`", ty.name()), span).with_help("use a value that fits in the target type, or use a wider integer type")); } Ok(n.to_string()) }

    fn expr_type(&mut self,e:&Expr)->Result<Option<Type>,Diag>{
        Ok(match e {
            Expr::Int(..)=>None,
            Expr::Bool(..)=>Some(Type::Bool),
            Expr::Char(..)=>Some(Type::U8),
            Expr::Str(..)=>Some(Type::Str),
            Expr::Null(..)=>None,
            Expr::Zero(..)=>None,
            Expr::Var(name,span)=>Some(self.lookup(name,*span)?.0),
            Expr::Group(inner,_)=>self.expr_type(inner)?,
            Expr::Unary{op:UnOp::Not,..}=>Some(Type::Bool),
            Expr::Unary{op:UnOp::Neg,expr,..}=>self.expr_type(expr)?,
            Expr::Binary{op,left,right,..}=>match op {
                BinOp::Add|BinOp::Sub|BinOp::Mul|BinOp::Div|BinOp::Mod => { let l=self.expr_type(left)?; let r=self.expr_type(right)?; l.or(r) }
                BinOp::NullCoalesce => { let l=self.expr_type(left)?; if matches!(l, Some(Type::Err(_))) { return Err(Diag::new("E120", "`??` cannot handle a fallible `!T` value", left.span()).with_help("handle errors with `else` / `else err` instead")); } l.and_then(|t| t.inner().cloned()) }
                _=>Some(Type::Bool)
            },
            Expr::Call{name,type_args,args,span}=>{
                if let Some(dot)=name.rfind('.') {
                    let en=&name[..dot];
                    let variant=&name[dot+1..];
                    if self.is_enum(en) {
                        let (_tag,payload)=self.enum_variant_info(en,variant,*span)?;
                        if payload.is_some() { return Ok(Some(Type::Struct(en.to_string()))); }
                        return Ok(Some(if self.enum_has_payload(en) { Type::Struct(en.to_string()) } else { Type::I32 }));
                    }
                }
                if let Some(gf)=self.generic_funcs.get(name).cloned() {
                    let map=self.infer_generic_map(&gf,type_args,args,&None,*span)?;
                    let ret=self.preview_type(&gf.ret,&map);
                    if ret==Type::Void {None} else {Some(ret)}
                } else {
                    if !type_args.is_empty() {
                        return Err(Diag::new("E131", format!("function `{}` is not generic", name), *span)
                            .with_help("remove the `<...>` type arguments"));
                    }
                    let sig=self.funcs.get(name).ok_or_else(|| Diag::new("E101", format!("undeclared function `{}`",name), *span))?;
                    if sig.ret==Type::Void {None} else {Some(sig.ret.clone())}
                }
            }
            Expr::AddrOf(inner,_)=>{ match self.expr_type(inner)? { Some(t)=>Some(Type::Ptr(Box::new(t))), None=>None } }
            Expr::Deref(inner,_)=>{ match self.expr_type(inner)? { Some(Type::Ptr(t))=>Some(*t), _=>None } }
            Expr::Field{expr,field,span}=>{
                if let Expr::Var(name,_) = expr.as_ref() {
                    if self.is_enum(name) {
                        let (_tag,payload)=self.enum_variant_info(name,field,*span)?;
                        if payload.is_some() { return Ok(Some(Type::Struct(name.clone()))); }
                        return Ok(Some(if self.enum_has_payload(name) { Type::Struct(name.clone()) } else { Type::I32 }));
                    }
                }
                let t=self.expr_type(expr)?; if let Some(n)=t.as_ref().and_then(|ty| self.struct_key_for_type(ty)) { let si=self.structs.get(&n).ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", n), *span))?; Some(si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on `{}`", field, n), *span))?.1) } else { None }
            }
            Expr::ArrowField{expr,field,span}=>{ let t=self.expr_type(expr)?; if let Some(Type::Ptr(inner))=t { if let Some(n)=self.struct_key_for_type(&inner) { let si=self.structs.get(&n).ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", n), *span))?; Some(si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on `{}`", field, n), *span))?.1) } else {None} } else {None} }
            Expr::Index{expr,..}=>{ match self.expr_type(expr)? { Some(Type::Array(_,inner))|Some(Type::Slice(inner))=>Some(*inner), Some(Type::Ptr(inner))=>Some(*inner), _=>None } }
            Expr::Slice{expr,..}=>{ match self.expr_type(expr)? { Some(Type::Array(_,inner))=>Some(Type::Slice(inner)), Some(Type::Slice(inner))=>Some(Type::Slice(inner)), _=>None } }
            Expr::Cast{ty,..}=>Some(ty.clone()),
            Expr::SizeOf(_,_)=>Some(Type::I64),
            Expr::AlignOf(_,_)=>Some(Type::I64),
            Expr::StructLit{name,type_args,span,..}=>{
                if type_args.is_empty() {
                    if self.struct_templates.contains_key(name) {
                        return Err(Diag::new("E131", format!("generic struct `{}` needs type arguments", name), *span)
                            .with_help(format!("write `{}<...> {{ ... }}`", name)));
                    }
                    Some(Type::Struct(name.clone()))
                } else {
                    let mut args=Vec::new();
                    for t in type_args { args.push(self.resolve_type(t)?); }
                    let key=self.instantiate_struct(name,&args).map_err(|d| Diag::new(d.code, d.msg, *span).with_help(d.help.unwrap_or_default()))?;
                    Some(Type::Struct(key))
                }
            }
        })
    }

    fn eval(&mut self,e:&Expr,hint:Option<Type>)->Result<(Type,String),Diag>{
        match e {
            Expr::Null(span)=>{ let ty=match hint { Some(t) if t.is_optional()=>t, Some(t)=>return Err(Diag::new("E104", format!("cannot assign `null` to non-optional type `{}`", t.name()), *span)), None=>return Err(Diag::new("E104","cannot infer type for `null` here", *span)) }; let v=match &ty { Type::Opt(inner)=> if matches!(inner.as_ref(), Type::Str|Type::Ptr(_)) {"null".into()} else if matches!(inner.as_ref(), Type::Bool) {"false".into()} else {"0".into()}, _=>"0".into() }; Ok((ty,v)) }
            Expr::Zero(span)=>{ let ty=hint.ok_or_else(|| Diag::new("E010","cannot infer type for zero initializer", *span))?; let v = match &ty { Type::Bool=>"false".into(), Type::Str|Type::Ptr(_)|Type::Opt(_)=>"null".into(), Type::Struct(_)|Type::Array(_,_)|Type::Slice(_)=>"zeroinitializer".into(), _=>"0".into() }; Ok((ty,v)) }
            Expr::Int(n,span)=>{ let ty=match &hint { Some(Type::Opt(inner)) if inner.is_int()=>inner.as_ref().clone(), Some(t) if t.is_int()=>t.clone(), Some(t)=>return Err(Self::mismatch(t,"a number",*span)), None=> if i32::try_from(*n).is_ok(){Type::I32}else if i64::try_from(*n).is_ok(){Type::I64}else{return Err(Diag::new("E103","number out of range for `i64`",*span).with_help("use a value between -9223372036854775808 and 9223372036854775807"));} }; let v=self.int_literal(*n,&ty,*span)?; if let Some(Type::Opt(inner))=&hint { if inner.as_ref()==&ty { return Ok((Type::Opt(Box::new(ty)), v)); } } Ok((ty, v)) }
            Expr::Bool(b,span)=>{ if let Some(Type::Opt(inner))=&hint { if inner.as_ref()==&Type::Bool { return Ok((Type::Opt(Box::new(Type::Bool)), b.to_string())); } } if let Some(t)=&hint { if *t!=Type::Bool { return Err(Self::mismatch(t,"`bool`",*span)); } } Ok((Type::Bool,b.to_string())) }
            Expr::Char(c,span)=>{ let ty = match &hint { Some(t) if matches!(t, Type::U8|Type::I8|Type::I32|Type::U32|Type::I64|Type::U64)=>t.clone(), Some(t)=>return Err(Self::mismatch(t,"a char",*span)), None=>Type::U8 }; Ok((ty.clone(), (*c as i128).to_string())) }
            Expr::Str(parts,span)=>{ if let Some(t)=&hint { let ok = *t==Type::Str || matches!(t, Type::Ptr(inner) if matches!(inner.as_ref(), Type::U8|Type::I8)); if !ok { return Err(Self::mismatch(t,"`str`",*span)); } } let mut text=String::new(); for p in parts { match p { Part::Lit(s)=>text.push_str(s), Part::Var(..)=>return Err(Diag::new("E105","`{var}` interpolation in string values is only supported in print/println for now", *span)) } } let ty = match &hint { Some(t) if matches!(t, Type::Ptr(inner) if matches!(inner.as_ref(), Type::U8|Type::I8)) => t.clone(), _ => Type::Str }; Ok((ty,self.string(&text))) }
            Expr::Var(name,span)=>{
                if let Ok((ty,ptr)) = self.lookup(name,*span) {
                    if let Some(want)=&hint {
                        if !Self::types_compat(&ty,want) {
                            if let Type::Opt(inner)=want {
                                if !Self::types_compat(&ty,inner) { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),*span)); }
                            } else {
                                return Err(Self::mismatch(want,&format!("`{}`",ty.name()),*span));
                            }
                        }
                    }
                    let v=self.load_maybe(&ty,&ptr,self.is_volatile(name));
                    Ok((ty,v))
                } else if self.funcs.contains_key(name) {
                    // function pointer as value (bootstrap)
                    let r = format!("@{}", name);
                    Ok((Type::Ptr(Box::new(Type::U8)), r))
                } else {
                    Err(Diag::new("E101", format!("undeclared variable `{}`", name), *span))
                }
            }
            Expr::Group(inner,_)=>self.eval(inner,hint),
            Expr::Unary{op,expr,span}=>self.eval_unary(*op,expr,*span,hint),
            Expr::Binary{op,left,right,span}=>self.eval_binary(*op,left,right,*span,hint),
            Expr::Call{name,type_args,args,span}=>self.eval_call(name,type_args,args,*span,hint),
            Expr::AddrOf(inner,span)=>self.eval_addr(inner,*span,hint),
            Expr::Deref(inner,span)=>{ let (inner_ty,_)=self.eval(inner,None)?; let pointee = match &inner_ty { Type::Ptr(t)=>t.as_ref().clone(), Type::Opt(t) if matches!(t.as_ref(), Type::Ptr(_)) => { if let Type::Ptr(p)=t.as_ref(){*p.clone()} else {return Err(Diag::new("E108","cannot dereference this value",*span));} }, _=>return Err(Diag::new("E108","cannot dereference a non-pointer value", *span)) }; let (pt,pv)=self.eval(inner,None)?; let _=pt; let vol = matches!(inner.as_ref(), Expr::Var(n,_) if self.is_volatile(n)) || self.lvalue_volatile(inner); let r=self.load_maybe(&pointee,&pv,vol); if let Some(want)=&hint { if !Self::types_compat(&pointee,want) { return Err(Self::mismatch(want,&format!("`{}`",pointee.name()),*span)); } return Ok((want.clone(),r)); } Ok((pointee,r)) }
            Expr::Field{expr,field,span}=>{
                if let Expr::Var(name,_) = expr.as_ref() {
                    if self.is_enum(name) {
                        let (v, payload) = self.enum_variant_info(name, field, *span)?;
                        if payload.is_some() {
                            return Err(Diag::new("E102", format!("enum variant `{}.{}` requires a payload value", name, field), *span)
                                .with_help(format!("use `{}.{ }(value)`", name, field)));
                        }
                        if self.enum_has_payload(name) {
                            let ety = Type::Struct(name.clone());
                            let agg0 = self.fresh("%t"); self.line(format!("{} = insertvalue {} undef, i32 {}, 0", agg0, self.enum_llvm_type(name), v));
                            // zero payload bytes by leaving undef then storing nothing; initialize via alloca+store
                            let ety_ll = self.enum_llvm_type(name);
                            let tmp = self.fresh("%v"); self.line(format!("{} = alloca {}", tmp, ety_ll));
                            self.line(format!("store {} {}, ptr {}", ety_ll, agg0, tmp));
                            let out = self.fresh("%t"); self.line(format!("{} = load {}, ptr {}", out, ety_ll, tmp));
                            return Ok((ety, out));
                        }
                        let out=self.int_literal(v as i128, &Type::I32, *span)?;
                        if let Some(want)=&hint { if !Self::types_compat(want,&Type::I32) { return Err(Self::mismatch(want,"`i32`",*span)); } return Ok((want.clone(),out)); }
                        return Ok((Type::I32,out));
                    }
                }
                self.eval_field(expr,field,*span,hint,false)
            },
            Expr::ArrowField{expr,field,span}=>self.eval_field(expr,field,*span,hint,true),
            Expr::Index{expr,index,span}=>self.eval_index(expr,index,*span,hint),
            Expr::Slice{expr,span}=>{ // return ptr (decay) for now
                let (ty,ptr)=self.eval_lvalue(expr)?; match &ty { Type::Array(_,inner)=>{ let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, i64 0", r, self.array_llvm(&ty)?, ptr)); if let Some(want)=&hint { let want_slice=Type::Slice(inner.clone()); if *want!=want_slice && *want!=Type::Ptr(inner.clone()) { return Err(Self::mismatch(want,&format!("`{}`",want_slice.name()),*span)); } } Ok((Type::Slice(inner.clone()), r)) }, Type::Slice(_)=>{ let v=self.load(&ty,&ptr); if let Some(want)=&hint { if ty!=*want { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),*span)); } } Ok((ty,v)) }, _=>Err(Diag::new("E102","slice syntax `[:]` requires an array or slice", *span)) }
            }
            Expr::SizeOf(ty,span)=>{ let ty=self.resolve_type(ty)?; let n=self.sizeof_type(&ty,*span)? as i128; let out=self.int_literal(n,&Type::I64,*span)?; if let Some(want)=&hint { if !Self::types_compat(want,&Type::I64) { return Err(Self::mismatch(want,"`i64`",*span)); } } Ok((Type::I64,out)) }
            Expr::AlignOf(ty,span)=>{ let ty=self.resolve_type(ty)?; let n=self.alignof_type(&ty,*span)? as i128; let out=self.int_literal(n,&Type::I64,*span)?; if let Some(want)=&hint { if !Self::types_compat(want,&Type::I64) { return Err(Self::mismatch(want,"`i64`",*span)); } } Ok((Type::I64,out)) }
            Expr::Cast{expr,ty,span}=>{ let (src_ty,val)=self.eval(expr,None)?; if src_ty==*ty { return Ok((ty.clone(),val)); } // simple int->int / int->ptr / ptr->ptr casts
                let r=self.fresh("%t"); let dst=llvm(ty); let src=llvm(&src_ty);
                if is_int(&src_ty) && is_int(ty) {
                    let sw = match &src_ty { Type::I8|Type::U8=>8, Type::I16|Type::U16=>16, Type::I32|Type::U32=>32, _=>64 };
                    let dw = match ty { Type::I8|Type::U8=>8, Type::I16|Type::U16=>16, Type::I32|Type::U32=>32, _=>64 };
                    let op = if sw == dw { "bitcast" } else if sw < dw { if is_unsigned(&src_ty) { "zext" } else { "sext" } } else { "trunc" };
                    if op == "bitcast" { self.line(format!("{} = add {} 0, {}", r, src, val)); } else { self.line(format!("{} = {} {} {} to {}", r, op, src, val, dst)); }
                    Ok((ty.clone(),r))
                }
                else if is_int(&src_ty) && matches!(ty, Type::Ptr(_)) { self.line(format!("{} = inttoptr {} {} to ptr", r, src, val)); Ok((ty.clone(),r)) }
                else if matches!(src_ty, Type::Ptr(_)) && is_int(ty) { self.line(format!("{} = ptrtoint ptr {} to {}", r, val, dst)); Ok((ty.clone(),r)) }
                else if matches!(src_ty, Type::Ptr(_)) && matches!(ty, Type::Ptr(_)) { Ok((ty.clone(),val)) }
                else { Err(Diag::new("E102", format!("unsupported cast from `{}` to `{}`", src_ty.name(), ty.name()), *span)) }
            }
            Expr::StructLit{name,type_args,fields,span}=>self.eval_struct_lit(name,type_args,fields,*span,hint),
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

    fn numeric_type(&mut self,left:&Expr,right:&Expr,hint:Option<Type>,span:Span)->Result<Type,Diag>{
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

    fn sizeof_type(&mut self, ty:&Type, span:Span)->Result<usize,Diag>{
        match ty {
            Type::I8|Type::U8|Type::Bool => Ok(1),
            Type::I16|Type::U16 => Ok(2),
            Type::I32|Type::U32 => Ok(4),
            Type::I64|Type::U64|Type::Usize|Type::Isize|Type::Str|Type::Ptr(_)|Type::Slice(_)=>Ok(8),
            Type::Opt(inner)=>self.sizeof_type(inner,span),
            Type::Err(inner)=>{
                let inner_sz=self.sizeof_type(inner,span)?;
                Ok(8 + ((inner_sz+7)/8)*8 + 8 + 8)
            }
            Type::Array(n,inner)=>Ok(n * self.sizeof_type(inner,span)?),
            Type::Struct(name)=>{
                if self.is_enum(name) {
                    if !self.enum_has_payload(name) { return Ok(4); }
                    let (psz,pal)=self.enum_payload_layout(name);
                    // struct {i32, [psz x i8]} with alignment pal (>=4)
                    let mut off=4usize;
                    let a=pal.max(1);
                    off = ((off + a - 1) / a) * a;
                    off += psz;
                    let total_align = 4usize.max(pal);
                    off = ((off + total_align - 1) / total_align) * total_align;
                    return Ok(off);
                }
                let si=self.structs.get(name).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", name), span))?;
                let mut off=0usize;
                for (_,fty) in &si.fields {
                    let a=self.alignof_type(fty,span)?;
                    let sz=self.sizeof_type(fty,span)?;
                    off = ((off + a - 1) / a) * a;
                    off += sz;
                }
                let align=self.alignof_type(ty,span)?;
                if align==0 { Ok(off) } else { Ok(((off + align - 1) / align) * align) }
            }
            Type::App(base,args)=>{
                let key=self.instantiate_struct(base,args).map_err(|d| Diag::new(d.code,d.msg,span).with_help(d.help.unwrap_or_default()))?;
                self.sizeof_type(&Type::Struct(key), span)
            }
            Type::Void=>Ok(0),
        }
    }
    fn alignof_type(&mut self, ty:&Type, span:Span)->Result<usize,Diag>{
        match ty {
            Type::I8|Type::U8|Type::Bool => Ok(1),
            Type::I16|Type::U16 => Ok(2),
            Type::I32|Type::U32 => Ok(4),
            Type::I64|Type::U64|Type::Usize|Type::Isize|Type::Str|Type::Ptr(_)|Type::Slice(_)=>Ok(8),
            Type::Opt(inner)=>self.alignof_type(inner,span),
            Type::Err(_)=>Ok(8),
            Type::Array(_,inner)=>self.alignof_type(inner,span),
            Type::Struct(name)=>{
                if self.is_enum(name) {
                    if !self.enum_has_payload(name) { return Ok(4); }
                    let (_psz,pal)=self.enum_payload_layout(name);
                    return Ok(4usize.max(pal));
                }
                let si=self.structs.get(name).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", name), span))?;
                let mut a=1usize;
                for (_,fty) in &si.fields { a=a.max(self.alignof_type(fty,span)?); }
                Ok(a)
            }
            Type::App(base,args)=>{
                let key=self.instantiate_struct(base,args).map_err(|d| Diag::new(d.code,d.msg,span).with_help(d.help.unwrap_or_default()))?;
                self.alignof_type(&Type::Struct(key), span)
            }
            Type::Void=>Ok(1),
        }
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
                if let (Some(a),Some(b)) = (&lt,&rt) {
                    if matches!(a, Type::Ptr(_)) && matches!(b, Type::Ptr(_)) {
                        let (_,l)=self.eval(left,Some(a.clone()))?; let (_,r)=self.eval(right,Some(b.clone()))?;
                        let pred=match op{BinOp::Eq=>"eq",BinOp::Neq=>"ne",_=>unreachable!()}; let out=self.fresh("%t");
                        self.line(format!("{} = icmp {} ptr {}, {}", out,pred,l,r)); return Ok((Type::Bool,out));
                    }
                }
                let ty = match (lt,rt) { (Some(Type::Bool),_)|(_,Some(Type::Bool))=>Type::Bool, (Some(a),Some(b)) if a.is_optional()||b.is_optional()=>return Err(Diag::new("E108","optional value must be compared with `null` or unwrapped with `??`", span)), (Some(Type::Str),_)|(_,Some(Type::Str))=>return Err(Diag::new("E102","type mismatch: `str` values cannot be compared with `==`/`!=` yet", span)), _=>self.numeric_type(left,right,None,span)? };
                let (_,l)=self.eval(left,Some(ty.clone()))?; let (_,r)=self.eval(right,Some(ty.clone()))?; let pred=match op{BinOp::Eq=>"eq",BinOp::Neq=>"ne",_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = icmp {} {} {}, {}", out,pred,llvm(&ty),l,r)); Ok((Type::Bool,out))
            }
            BinOp::And|BinOp::Or => { if let Some(want)=&hint { if *want!=Type::Bool { return Err(Self::mismatch(want,"`bool`",span)); } } let (_,l)=self.eval(left,Some(Type::Bool))?; let (_,r)=self.eval(right,Some(Type::Bool))?; let instr=match op{BinOp::And=>"and",BinOp::Or=>"or",_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = {} i1 {}, {}", out,instr,l,r)); Ok((Type::Bool,out)) }
            BinOp::NullCoalesce => {
                let lt=self.expr_type(left)?; let opt_ty=lt.ok_or_else(|| Diag::new("E102","cannot infer type for `??` left operand", span))?;
                if matches!(opt_ty, Type::Err(_)) { return Err(Diag::new("E120", "`??` cannot handle a fallible `!T` value", left.span()).with_help("handle errors with `else` / `else err` instead")); }
                let inner = opt_ty.inner().cloned().ok_or_else(|| Diag::new("E102", format!("`??` expects an optional type, found `{}`", opt_ty.name()), left.span()))?;
                let (lty,lv)=self.eval(left,Some(opt_ty.clone()))?; let _=lty; let rv=self.value(right,&inner)?;
                let is_null = match &opt_ty { Type::Opt(inner) if matches!(inner.as_ref(), Type::Str|Type::Ptr(_)) => { let r=self.fresh("%t"); self.line(format!("{} = icmp eq ptr {}, null", r, lv)); r } Type::Opt(inner) => { let z = if matches!(inner.as_ref(), Type::Bool) {"false"} else {"0"}; let r=self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, {}", r, llvm(inner), lv, z)); r } _=>{ let r=self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, 0", r, llvm(&opt_ty), lv)); r } };
                let out=self.fresh("%t"); self.line(format!("{} = select i1 {}, {} {}, {} {}", out,is_null,llvm(&inner),rv,llvm(&inner),lv)); Ok((inner,out))
            }
        }
    }

    fn struct_alias_compat(a:&str,b:&str)->bool{
        a==b || a.ends_with(&format!(".{}", b)) || b.ends_with(&format!(".{}", a))
    }
    fn types_compat(a:&Type,b:&Type)->bool{
        if a==b { return true; }
        match (a,b) {
            (Type::Struct(x), Type::Struct(y)) => Self::struct_alias_compat(x,y),
            (Type::Ptr(x), Type::Ptr(y)) => Self::types_compat(x,y),
            (Type::Opt(x), Type::Opt(y)) => Self::types_compat(x,y),
            (Type::Err(x), Type::Err(y)) => Self::types_compat(x,y),
            (Type::Array(n1,x), Type::Array(n2,y)) => n1==n2 && Self::types_compat(x,y),
            (Type::Slice(x), Type::Slice(y)) => Self::types_compat(x,y),
            _ => false,
        }
    }
    fn value(&mut self,e:&Expr,want:&Type)->Result<String,Diag>{ let (ty,v)=self.eval(e,Some(want.clone()))?;
        if let Type::Err(inner)=&ty {
            return Err(Diag::new("E120", format!("fallible value `!{}` must be handled with `else`", inner.name()), e.span())
                .with_help("bind it with `T value = call() else { ... }` or `T value = call() else err { ... }`"));
        }
        if Self::types_compat(&ty,want) { return Ok(v); } // allow str -> *u8/*i8 for C interop
        if matches!((&ty, want), (Type::Str, Type::Ptr(inner)) if matches!(inner.as_ref(), Type::U8|Type::I8)) { return Ok(v); }
        if matches!((&ty, want), (Type::Ptr(inner), Type::Ptr(w)) if Self::types_compat(inner,w)) { return Ok(v); }
        if let Type::Opt(inner) = want { if Self::types_compat(&ty, inner) { return Ok(v); } }
        return Err(Self::mismatch(want,&format!("`{}`",ty.name()), e.span())); }

    fn eval_call(&mut self,name:&str,type_args:&[Type],args:&[Expr],span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        // Enum payload constructor: Enum.Variant(value)
        if let Some(dot)=name.rfind('.') {
            let en = &name[..dot];
            let variant = &name[dot+1..];
            if self.is_enum(en) {
                let (tag, payload_ty) = self.enum_variant_info(en, variant, span)?;
                if let Some(pty)=payload_ty {
                    if args.len()!=1 { return Err(Diag::new("E102", format!("enum variant `{}.{}` expects 1 payload argument", en, variant), span)); }
                    let v=self.value(&args[0], &pty)?;
                    let ety=Type::Struct(en.to_string());
                    let agg0=self.fresh("%t"); self.line(format!("{} = insertvalue {} undef, i32 {}, 0", agg0, self.enum_llvm_type(en), tag));
                    let agg1=self.store_payload_into_enum(en, &agg0, &pty, &v);
                    return Ok((ety, agg1));
                } else {
                    return Err(Diag::new("E102", format!("enum variant `{}.{}` has no payload", en, variant), span)
                        .with_help(format!("use `{}.{}` without parentheses", en, variant)));
                }
            }
        }
        // atomics (M5 minimal, seq_cst)
        if name == "atomic_load" || name == "core.atomic.load" {
            if args.len()!=1 { return Err(Diag::new("E102","atomic_load expects 1 argument (ptr)", span)); }
            let (pty, pv) = self.eval(&args[0], None)?;
            let inner = match &pty { Type::Ptr(t)=>t.as_ref().clone(), _=>return Err(Diag::new("E102","atomic_load expects a pointer argument", args[0].span())) };
            let r=self.fresh("%t"); self.line(format!("{} = load atomic {} , ptr {} seq_cst, align {}", r, llvm(&inner), pv, align_of(&inner)));
            return Ok((inner,r));
        }
        if name == "atomic_store" || name == "core.atomic.store" {
            if args.len()!=2 { return Err(Diag::new("E102","atomic_store expects 2 arguments (ptr, value)", span)); }
            let (pty, pv) = self.eval(&args[0], None)?;
            let inner = match &pty { Type::Ptr(t)=>t.as_ref().clone(), _=>return Err(Diag::new("E102","atomic_store expects a pointer as first argument", args[0].span())) };
            let vv = self.value(&args[1], &inner)?;
            self.line(format!("store atomic {} {} , ptr {} seq_cst, align {}", llvm(&inner), vv, pv, align_of(&inner)));
            return Ok((Type::Void,"void".into()));
        }
        if name == "atomic_add" || name == "core.atomic.add" {
            if args.len()!=2 { return Err(Diag::new("E102","atomic_add expects 2 arguments (ptr, value)", span)); }
            let (pty, pv) = self.eval(&args[0], None)?;
            let inner = match &pty { Type::Ptr(t)=>t.as_ref().clone(), _=>return Err(Diag::new("E102","atomic_add expects a pointer as first argument", args[0].span())) };
            let vv = self.value(&args[1], &inner)?;
            let r=self.fresh("%t"); self.line(format!("{} = atomicrmw add ptr {}, {} {} seq_cst, align {}", r, pv, llvm(&inner), vv, align_of(&inner)));
            return Ok((inner,r));
        }
        if name == "atomic_sub" || name == "core.atomic.sub" {
            if args.len()!=2 { return Err(Diag::new("E102","atomic_sub expects 2 arguments (ptr, value)", span)); }
            let (pty, pv) = self.eval(&args[0], None)?;
            let inner = match &pty { Type::Ptr(t)=>t.as_ref().clone(), _=>return Err(Diag::new("E102","atomic_sub expects a pointer as first argument", args[0].span())) };
            let vv = self.value(&args[1], &inner)?;
            let r=self.fresh("%t"); self.line(format!("{} = atomicrmw sub ptr {}, {} {} seq_cst, align {}", r, pv, llvm(&inner), vv, align_of(&inner)));
            return Ok((inner,r));
        }
        if name == "atomic_cas" || name == "core.atomic.cas" {
            if args.len()!=3 { return Err(Diag::new("E102","atomic_cas expects 3 arguments (ptr, expected, new)", span)); }
            let (pty, pv) = self.eval(&args[0], None)?;
            let inner = match &pty { Type::Ptr(t)=>t.as_ref().clone(), _=>return Err(Diag::new("E102","atomic_cas expects a pointer as first argument", args[0].span())) };
            let ev = self.value(&args[1], &inner)?;
            let nv = self.value(&args[2], &inner)?;
            let pair=self.fresh("%t"); self.line(format!("{} = cmpxchg ptr {}, {} {}, {} {} seq_cst seq_cst, align {}", pair, pv, llvm(&inner), ev, llvm(&inner), nv, align_of(&inner)));
            let ok=self.fresh("%t"); self.line(format!("{} = extractvalue {{ {} , i1 }} {}, 1", ok, llvm(&inner), pair));
            return Ok((Type::Bool, ok));
        }
        // builtin: core/cpu
        if name == "cpu.halt" || name == "halt" {
            if !args.is_empty() { return Err(Diag::new("E102", "cpu.halt() takes no arguments", span)); }
            self.line("call void asm sideeffect \"hlt\", \"\"()".to_string());
            return Ok((Type::Void, "void".into()));
        }
        if name == "asm" {
            if args.len() != 1 { return Err(Diag::new("E102", "asm() takes one string argument", span)); }
            if let Expr::Str(parts,_) = &args[0] {
                let mut s = String::new();
                for p in parts { if let Part::Lit(t)=p { s.push_str(t); } }
                let esc = s.replace('\\', "\\\\").replace('"', "\\\"");
                self.line(format!("call void asm sideeffect \"{}\", \"\"()", esc));
                return Ok((Type::Void, "void".into()));
            }
            return Err(Diag::new("E102", "asm() argument must be a string literal", span));
        }
        let call_name = if let Some(gf)=self.generic_funcs.get(name).cloned() {
            let mut resolved_explicit=Vec::new();
            for t in type_args { resolved_explicit.push(self.resolve_type(t)?); }
            let map=self.infer_generic_map(&gf,&resolved_explicit,args,&hint,span)?;
            self.instantiate_func(name,&map)?
        } else {
            if !type_args.is_empty() {
                return Err(Diag::new("E131", format!("function `{}` is not generic", name), span)
                    .with_help("remove the `<...>` type arguments"));
            }
            name.to_string()
        };
        let sig=self.funcs.get(&call_name).cloned().ok_or_else(|| Diag::new("E101", format!("undeclared function `{}`", name), span).with_help("declare the function, import it with `#using`, or check the spelling"))?;
        if args.len()!=sig.params.len() { return Err(Diag::new("E102", format!("function `{}` expects {} argument(s), found {}", name, sig.params.len(), args.len()), span).with_help(format!("pass exactly {} argument(s) to `{}`", sig.params.len(), name))); }
        let mut vals=Vec::new(); for (arg,want) in args.iter().zip(sig.params.iter()) { let v=self.value(arg,want)?; vals.push(format!("{} {}", self.abi_type(want), v)); }
        if sig.ret==Type::Void { if let Some(want)=hint { return Err(Self::mismatch(&want,"`void`",span)); } self.line(format!("call void @{}({})", call_name, vals.join(", "))); return Ok((Type::Void,"void".into())); }
        if let Type::Err(inner)=&sig.ret {
            if !matches!(hint, Some(Type::Err(_))) {
                return Err(Diag::new("E120", format!("fallible call to `{}` returns `!{}` and must be handled with `else`", name, inner.name()), span)
                    .with_help(format!("handle it with `{} v = {}() else {{ ... }}` or `{} v = {}() else err {{ ... }}`", inner.name(), name, inner.name(), name)));
            }
        }
        if let Some(want)=hint { if !Self::types_compat(&want,&sig.ret) { return Err(Self::mismatch(&want,&format!("`{}`",sig.ret.name()),span)); } let rty=want.clone(); let r=self.fresh("%t"); self.line(format!("{} = call {} @{}({})", r, self.abi_type(&sig.ret), call_name, vals.join(", "))); return Ok((rty,r)); }
        let r=self.fresh("%t"); self.line(format!("{} = call {} @{}({})", r, self.abi_type(&sig.ret), call_name, vals.join(", "))); Ok((sig.ret,r))
    }

    fn eval_addr(&mut self,inner:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        let (ty,ptr)=self.eval_lvalue(inner)?; let pty=Type::Ptr(Box::new(ty.clone()));
        if let Some(want)=&hint { if !Self::types_compat(want,&pty) { return Err(Self::mismatch(want,&format!("`{}`",pty.name()),span)); } }
        Ok((pty,ptr))
    }

    fn lvalue_volatile(&self,e:&Expr)->bool{
        match e {
            Expr::Var(name,_) => self.is_volatile(name),
            Expr::Deref(inner,_) => matches!(inner.as_ref(), Expr::Var(n,_) if self.is_volatile(n)) || self.lvalue_volatile(inner),
            Expr::Field{expr,..} | Expr::ArrowField{expr,..} | Expr::Index{expr,..} => matches!(expr.as_ref(), Expr::Var(n,_) if self.is_volatile(n)) || self.lvalue_volatile(expr),
            _=>false,
        }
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
        let (base_ty, base_ptr) = if arrow { let (ty,v)=self.eval(expr,None)?; match ty { Type::Ptr(inner)=>match self.struct_key_for_type(&inner) { Some(n)=>(n,v), None=>return Err(Diag::new("E102","`->` requires pointer to struct", span)) }, _=>return Err(Diag::new("E102","`->` requires a pointer", span)) } } else { let (ty,ptr)=self.eval_lvalue(expr)?; match self.struct_key_for_type(&ty) { Some(n)=>(n,ptr), None=>return Err(Diag::new("E102","field access requires a struct", span)) } };
        let si=self.structs.get(&base_ty).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", base_ty), span))?;
        let (idx,fty)=si.field_index(field).ok_or_else(|| Diag::new("E102", format!("no field `{}` on struct `{}`", field, base_ty), span).with_help("check the field name or the struct definition"))?;
        let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 {}", r, self.struct_llvm(&si), base_ptr, idx)); Ok((fty,r))
    }
    fn eval_field(&mut self,expr:&Expr,field:&str,span:Span,hint:Option<Type>,arrow:bool)->Result<(Type,String),Diag>{
        let (fty,ptr)=self.field_ptr(expr,field,span,arrow)?; let vol = matches!(expr, Expr::Var(n,_) if self.is_volatile(n)) || self.lvalue_volatile(expr); let v=self.load_maybe(&fty,&ptr,vol); if let Some(want)=&hint { if !Self::types_compat(&fty,want) { return Err(Self::mismatch(want,&format!("`{}`",fty.name()),span)); } return Ok((want.clone(),v)); } Ok((fty,v))
    }
    fn index_ptr(&mut self,expr:&Expr,index:&Expr,span:Span)->Result<(Type,String),Diag>{
        let (arr_ty,arr_ptr)=self.eval_lvalue(expr)?; let (_,idx)=self.eval(index,Some(Type::I64)).or_else(|_| self.eval(index,Some(Type::I32)))?;
        match &arr_ty { Type::Array(_,inner)=>{ let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 0, {} {}", r, self.array_llvm_t(&arr_ty), arr_ptr, if idx.parse::<i128>().is_ok(){"i64"}else{"i64"}, idx)); Ok((*inner.clone(),r)) }
            Type::Slice(inner)=>{ let base=self.load(&Type::Ptr(inner.clone()), &arr_ptr); let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, {} {}", r, self.llvm_layout(inner), base, "i64", idx)); Ok((inner.as_ref().clone(),r)) }
            Type::Ptr(inner)=>{ let base=self.load(&Type::Ptr(inner.clone()), &arr_ptr); let r=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i64 {}", r, self.llvm_layout(inner), base, idx)); Ok((inner.as_ref().clone(),r)) }
            _=>Err(Diag::new("E102","indexing requires array, slice, or pointer", span)) }
    }
    fn eval_index(&mut self,expr:&Expr,index:&Expr,span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{ let (ty,ptr)=self.index_ptr(expr,index,span)?; let vol = matches!(expr, Expr::Var(n,_) if self.is_volatile(n)) || self.lvalue_volatile(expr); let v=self.load_maybe(&ty,&ptr,vol); if let Some(want)=&hint { if !Self::types_compat(&ty,want) { return Err(Self::mismatch(want,&format!("`{}`",ty.name()),span)); } return Ok((want.clone(),v)); } Ok((ty,v)) }

    fn struct_llvm(&self,si:&StructInfo)->String{ let fields:Vec<String>=si.fields.iter().map(|(_,t)| self.llvm_layout(t)).collect(); format!("{{ {} }}", fields.join(", ")) }
    fn array_llvm_t(&self,ty:&Type)->String{ match ty { Type::Array(n,inner)=>format!("[{} x {}]", n, self.llvm_layout(inner)), _=>"".into() } }

    fn eval_struct_lit(&mut self,name:&str,type_args:&[Type],fields:&[(String,Expr)],span:Span,hint:Option<Type>)->Result<(Type,String),Diag>{
        let key = if !type_args.is_empty() {
            let mut args=Vec::new();
            for t in type_args { args.push(self.resolve_type(t)?); }
            self.instantiate_struct(name,&args)?
        } else {
            if self.struct_templates.contains_key(name) {
                return Err(Diag::new("E131", format!("generic struct `{}` needs type arguments", name), span)
                    .with_help(format!("write `{}<...> {{ ... }}`", name)));
            }
            name.to_string()
        };
        let si=self.structs.get(&key).cloned().ok_or_else(|| Diag::new("E101", format!("unknown struct `{}`", key), span))?;
        let sty=Type::Struct(key.clone());
        if let Some(want)=&hint { if !Self::types_compat(want,&sty) { return Err(Self::mismatch(want,&format!("`{}`",key),span)); } }
        let ptr=self.alloca(&sty);
        for (fname, fexpr) in fields {
            let (idx,fty)=si.field_index(fname).ok_or_else(|| Diag::new("E102", format!("no field `{}` on struct `{}`", fname, key), fexpr.span()))?;
            let v=self.value(fexpr,&fty)?; let fp=self.fresh("%t"); self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 {}", fp, self.struct_llvm(&si), ptr, idx)); self.store(&fty,&v,&fp);
        }
        let v=self.load(&sty, &ptr);
        Ok((sty, v))
    }

    fn print_lit(&mut self,s:&str){ let cp=self.obf_checkpoint(); let v=self.string(s); let f=self.string("%s"); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @printf(ptr {}, ptr {})", r,f,v)); self.emit_obf_wipes_since(cp); }
    fn printf(&mut self,fmt:&str,ty:&str,val:&str){ let cp=self.obf_checkpoint(); let f=self.string(fmt); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @printf(ptr {}, {} {})", r,f,ty,val)); self.emit_obf_wipes_since(cp); }
    fn print_value(&mut self,ty:&Type,v:&str){ match ty { Type::I32|Type::I8|Type::I16|Type::U8|Type::U16|Type::U32=>self.printf("%d","i32",v), Type::I64|Type::U64|Type::Usize|Type::Isize=>self.printf("%lld","i64",v), Type::Str|Type::Ptr(_)=>self.printf("%s","ptr",v), Type::Bool=>{ let t=self.string("true"); let f=self.string("false"); let r=self.fresh("%t"); self.line(format!("{} = select i1 {}, ptr {}, ptr {}", r,v,t,f)); self.printf("%s","ptr",&r); } Type::Opt(inner)=>self.print_value(inner,v), _=>self.printf("%lld","i64",v) } }
    fn print_var(&mut self,name:&str,span:Span)->Result<(),Diag>{ let (ty,ptr)=self.lookup(name,span)?; let v=self.load(&ty,&ptr); self.print_value(&ty,&v); Ok(()) }
    fn print_expr(&mut self,e:&Expr)->Result<(),Diag>{
        match e {
            Expr::Str(parts,_)=>{ let has_interp=parts.iter().any(|p|matches!(p,Part::Var(..))); if has_interp { for p in parts { match p { Part::Lit(s)=>self.print_lit(s), Part::Var(name,start,end)=>self.print_var(name,Span{start:*start,end:*end})? } } return Ok(()); } let (_,v)=self.eval(e,Some(Type::Str))?; self.print_value(&Type::Str,&v); }
            Expr::Var(name,span)=>self.print_var(name,*span)?,
            Expr::Int(n,span)=>{ if i64::try_from(*n).is_err(){ return Err(Diag::new("E103","number out of range for `i64`",*span).with_help("use a value between -9223372036854775808 and 9223372036854775807")); } self.print_lit(&n.to_string()); }
            Expr::Bool(b,_)=>self.print_lit(&b.to_string()),
            _=>{ let (ty,v)=self.eval(e,None)?; if let Type::Err(inner)=&ty { return Err(Diag::new("E120", format!("fallible value `!{}` must be handled with `else`", inner.name()), e.span()).with_help("bind it with `T value = call() else { ... }` or `T value = call() else err { ... }`")); } self.print_value(&ty,&v); }
        }
        Ok(())
    }

    fn emit_defer_stmt(&mut self,s:&Stmt)->Result<(),Diag>{
        match s {
            Stmt::DeferBlock(stmts) => {
                for st in stmts { self.emit_defer_stmt(st)?; }
            }
            Stmt::Return(_, span) => {
                return Err(Diag::new("E010", "`return` is not allowed inside `defer`", *span));
            }
            Stmt::Fail(_, span) => {
                return Err(Diag::new("E010", "`fail` is not allowed inside `defer`", *span));
            }
            _ => { self.emit_stmt(s)?; }
        }
        Ok(())
    }

    fn emit_all_defers(&mut self)->Result<(),Diag>{
        let mut all: Vec<Stmt> = Vec::new();
        for scope in self.defers.iter().rev() { for s in scope.iter().rev() { all.push(s.clone()); } }
        let saved = self.terminated;
        self.terminated = false;
        for s in all { self.emit_defer_stmt(&s)?; }
        self.terminated = saved;
        Ok(())
    }

    fn emit_write(&mut self, target:&Expr, value:&Expr)->Result<(),Diag>{
        // support io.stderr <- "..." and io.stdout <- "..."
        if let Expr::Field{expr,field,..} = target {
            if let Expr::Var(name,_) = expr.as_ref() {
                if name == "io" && (field=="stderr" || field=="stdout") {
                    let stream = if field=="stderr" { "@stderr" } else { "@stdout" };
                    let stream_val = self.fresh("%t");
                    self.line(format!("{} = load ptr, ptr {}", stream_val, stream));
                    let (ty,val)=self.eval(value, Some(Type::Str)).or_else(|_| self.eval(value,None))?;
                    match ty {
                        Type::Str => { let cp=self.obf_checkpoint(); let fmt=self.string("%s"); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @fprintf(ptr {}, ptr {}, ptr {})", r, stream_val, fmt, val)); self.emit_obf_wipes_since(cp); }
                        _ => { let cp=self.obf_checkpoint(); let s=self.value(&Expr::Str(vec![Part::Lit(format!("<{:?}>", ty))], Span{start:0,end:0}), &Type::Str)?; let fmt=self.string("%s"); let r=self.fresh("%t"); self.line(format!("{} = call i32 (ptr, ...) @fprintf(ptr {}, ptr {}, ptr {})", r, stream_val, fmt, s)); self.emit_obf_wipes_since(cp); }
                    }
                    let _ = self.fresh("%t");
                    return Ok(());
                }
            }
        }
        Err(Diag::new("E010","unsupported write target (only io.stderr/io.stdout are supported for now)", target.span()))
    }

    fn build_err_result(&mut self, ok: bool, val: Option<(&str,&Type)>, err: Option<(&str,&str)>, inner: &Type) -> String {
        let rty = self.err_result_llvm(inner);
        let mut cur = self.fresh("%t");
        self.line(format!("{} = insertvalue {} zeroinitializer, i1 {}, 0", cur, rty, if ok { "true" } else { "false" }));
        if let Some((v, vty)) = val {
            let next = self.fresh("%t");
            self.line(format!("{} = insertvalue {} {}, {} {}, 1", next, rty, cur, self.abi_type(vty), v));
            cur = next;
        }
        if let Some((code, msg)) = err {
            let (ci, mi) = if *inner == Type::Void { (1, 2) } else { (2, 3) };
            let cnext = self.fresh("%t");
            self.line(format!("{} = insertvalue {} {}, i32 {}, {}", cnext, rty, cur, code, ci));
            cur = cnext;
            let mnext = self.fresh("%t");
            self.line(format!("{} = insertvalue {} {}, ptr {}, {}", mnext, rty, cur, msg, mi));
            cur = mnext;
        }
        cur
    }

    fn eval_error_value(&mut self, expr: &Expr) -> Result<(String,String),Diag> {
        let et = self.expr_type(expr)?;
        match et {
            Some(Type::Struct(ref n)) if n == "Error" => {
                let et = Type::Struct("Error".into());
                let (_ty, ev) = self.eval(expr, Some(et))?;
                let st = self.struct_llvm_type("Error");
                let code = self.fresh("%t");
                self.line(format!("{} = extractvalue {} {}, 0", code, st, ev));
                let msg = self.fresh("%t");
                self.line(format!("{} = extractvalue {} {}, 1", msg, st, ev));
                Ok((code, msg))
            }
            Some(Type::Struct(ref n)) => Err(Diag::new("E122", format!("`fail` expects an `Error` value or an integer code, found `{}`", n), expr.span())
                .with_help("construct one with `Error { code: ..., message: ... }`")),
            _ => {
                let code = self.value(expr, &Type::I32).map_err(|d| Diag::new("E122", d.msg, expr.span())
                    .with_help("`fail` accepts an `Error { code, message }` value or an `i32` error code"))?;
                let msg = self.string("error");
                Ok((code, msg))
            }
        }
    }

    fn emit_err_handler(&mut self, result_val: &str, inner: &Type, else_bind: &Option<(String,Span)>, else_body: &[Stmt], else_span: Span) -> Result<(),Diag> {
        let res_llvm = self.err_result_llvm(inner);
        let (code_idx, msg_idx) = if *inner == Type::Void { (1, 2) } else { (2, 3) };
        let code = self.fresh("%t");
        self.line(format!("{} = extractvalue {} {}, {}", code, res_llvm, result_val, code_idx));
        let msg = self.fresh("%t");
        self.line(format!("{} = extractvalue {} {}, {}", msg, res_llvm, result_val, msg_idx));
        self.push_scope();
        if let Some((ename, espan)) = else_bind {
            let err_ty = Type::Struct("Error".into());
            let ptr = self.alloca(&err_ty);
            let st = self.struct_llvm_type("Error");
            let f0 = self.fresh("%t");
            self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 0", f0, st, ptr));
            self.store(&Type::I32, &code, &f0);
            let f1 = self.fresh("%t");
            self.line(format!("{} = getelementptr {}, ptr {}, i32 0, i32 1", f1, st, ptr));
            self.store(&Type::Str, &msg, &f1);
            self.define(ename.clone(), err_ty, ptr, *espan)?;
        }
        for st in else_body { self.emit_stmt(st)?; }
        self.pop_scope_with_defers()?;
        if !self.terminated {
            return Err(Diag::new("E121", "`else` handler must exit the scope (use `return`, `break`, `continue`, or `fail`)", else_span)
                .with_help("add an explicit `return`, `break`, `continue`, or `fail` inside the handler"));
        }
        Ok(())
    }

    fn emit_stmt(&mut self,s:&Stmt)->Result<(),Diag>{
        if self.terminated { return Ok(()); }
        match s {
            Stmt::Let{ty,name,span,value,volatile}=>{ let v=self.value(value,ty)?; let ptr=self.alloca(ty); self.store(ty,&v,&ptr); self.define_vol(name.clone(),ty.clone(),ptr,*volatile,*span)?; }
            Stmt::LetElse{ty,name,span,value,else_bind,else_body,else_span,volatile}=>{
                let rhs_ty = self.expr_type(value)?;
                match rhs_ty {
                    Some(Type::Err(inner_box)) => {
                        let inner = *inner_box;
                        if *ty != inner {
                            return Err(Diag::new("E102", format!("type mismatch: `{}` binding cannot receive `!{}`", name, inner.name()), *span)
                                .with_help(format!("declare the binding as `{} {} = ... else {{ ... }}`", inner.name(), name)));
                        }
                        if *ty == Type::Void {
                            return Err(Diag::new("E102", format!("cannot bind a value from `!void` using `{}`", name), *span)
                                .with_help("call the function as a statement, e.g. `call() else err { ... }`"));
                        }
                        let want = Type::Err(Box::new(inner.clone()));
                        let (_rty, rhs_v) = self.eval(value, Some(want.clone()))?;
                        let ok = self.fresh("%t");
                        self.line(format!("{} = extractvalue {} {}, 0", ok, self.err_result_llvm(&inner), rhs_v));
                        let ok_l = self.fresh("ok");
                        let err_l = self.fresh("err");
                        let end_l = self.fresh("result.end");
                        self.cond_br(&ok, &ok_l, &err_l);
                        self.label(&err_l);
                        self.emit_err_handler(&rhs_v, &inner, else_bind, else_body, *else_span)?;
                        self.br(&end_l);
                        self.label(&ok_l);
                        let val = self.fresh("%t");
                        self.line(format!("{} = extractvalue {} {}, 1", val, self.err_result_llvm(&inner), rhs_v));
                        let ptr=self.alloca(ty); self.store_maybe(ty,&val,&ptr,*volatile); self.define_vol(name.clone(),ty.clone(),ptr,*volatile,*span)?;
                        self.br(&end_l);
                        self.label(&end_l);
                    }
                    Some(Type::Opt(inner)) => {
                        if *ty != *inner {
                            return Err(Diag::new("E102", format!("type mismatch: `{}` binding cannot unwrap `?{}`", name, inner.name()), *span)
                                .with_help(format!("declare the binding as `{} {} = ... else {{ ... }}`", inner.name(), name)));
                        }
                        if let Some((_bname, bspan)) = else_bind {
                            return Err(Diag::new("E123", "optional `?T` values do not carry an error payload to bind in `else`", *bspan)
                                .with_help("use `else { ... }` without a binding; only `!T` supports `else err { ... }`"));
                        }
                        let want = Type::Opt(Box::new((*inner).clone()));
                        let (_rty, rhs_v) = self.eval(value, Some(want))?;
                        let is_null = if rhs_v == "null" {
                            "true".to_string()
                        } else {
                            let c = self.fresh("%t");
                            match inner.as_ref() {
                                Type::Str|Type::Ptr(_)|Type::Slice(_)|Type::Array(_,_)|Type::Struct(_) => {
                                    self.line(format!("{} = icmp eq ptr {}, null", c, rhs_v));
                                }
                                Type::Bool => {
                                    self.line(format!("{} = icmp eq i1 {}, false", c, rhs_v));
                                }
                                _ => {
                                    self.line(format!("{} = icmp eq {} {}, 0", c, llvm(&inner), rhs_v));
                                }
                            }
                            c
                        };
                        let ok_l = self.fresh("ok");
                        let err_l = self.fresh("err");
                        let end_l = self.fresh("okend");
                        self.cond_br(&is_null, &err_l, &ok_l);
                        self.label(&err_l);
                        self.push_scope();
                        for st in else_body { self.emit_stmt(st)?; }
                        self.pop_scope_with_defers()?;
                        if !self.terminated {
                            return Err(Diag::new("E121", "`else` handler must exit the scope (use `return`, `break`, or `continue`)", *else_span)
                                .with_help("add an explicit `return`, `break`, or `continue` inside the handler"));
                        }
                        self.br(&end_l);
                        self.label(&ok_l);
                        let ptr=self.alloca(ty); self.store_maybe(ty,&rhs_v,&ptr,*volatile); self.define_vol(name.clone(),ty.clone(),ptr,*volatile,*span)?;
                        self.br(&end_l);
                        self.label(&end_l);
                    }
                    Some(other) => {
                        return Err(Diag::new("E102", format!("`else` requires a `?T` or `!T` value, found `{}`", other.name()), value.span())
                            .with_help("remove `else` or call a function returning `?T` / `!T`"));
                    }
                    None => {
                        return Err(Diag::new("E102", "`else` requires a value of type `?T` or `!T`", value.span())
                            .with_help("remove `else` or call a function returning `?T` / `!T`"));
                    }
                }
            }
            Stmt::Assign{name,span,op,value}=>{ let (ty,ptr)=self.lookup(name,*span)?; let vol=self.is_volatile(name); let v=match op { AssignOp::Assign=>self.value(value,&ty)?, _=>{ let cur=self.load_maybe(&ty,&ptr,vol); let rhs=self.value(value,&ty)?; let instr=match op{AssignOp::Add=>"add",AssignOp::Sub=>"sub",AssignOp::Mul=>"mul",AssignOp::Div=> if is_unsigned(&ty){"udiv"} else {"sdiv"},AssignOp::Mod=> if is_unsigned(&ty){"urem"} else {"srem"},_=>unreachable!()}; let out=self.fresh("%t"); self.line(format!("{} = {} {} {}, {}", out,instr,llvm(&ty),cur,rhs)); out } }; self.store_maybe(&ty,&v,&ptr,vol); }
            Stmt::AssignTarget{target,value}=>{ let (ty,ptr)=self.eval_lvalue(target)?; let v=self.value(value,&ty)?; let vol=self.lvalue_volatile(target); self.store_maybe(&ty,&v,&ptr,vol); }
            Stmt::Print{args,newline}=>{
                if self.freestanding { return Err(Diag::new("E401","print/println is not available in freestanding mode", Span{start:0,end:0})); }
                for a in args { self.print_expr(a)?; } if *newline { self.print_lit("\n"); }
            }
            Stmt::Return(expr,span)=>{
                let cur_ret=self.funcs.get("__current__").map(|s|s.ret.clone()).unwrap_or(Type::Void);
                match (cur_ret, expr) {
                    (Type::Void,None)=>{ self.emit_all_defers()?; self.line("ret void".into()); self.terminated=true; }
                    (Type::Void,Some(e))=>return Err(Diag::new("E102","void function should not return a value", e.span()).with_help("remove the returned value or declare a return type")),
                    (Type::Err(inner), maybe_expr) => {
                        if *inner == Type::Void {
                            if let Some(e) = maybe_expr {
                                return Err(Diag::new("E102", "function returning `!void` should not return a value", e.span())
                                    .with_help("use `return` alone for success or `fail ...` for failure"));
                            }
                            let agg = self.build_err_result(true, None, None, &inner);
                            self.emit_all_defers()?;
                            self.line(format!("ret {} {}", self.err_result_llvm(&inner), agg));
                            self.terminated=true;
                        } else {
                            let e = match maybe_expr {
                                Some(e) => e,
                                None => return Err(Diag::new("E107", format!("expected a `{}` return value", inner.name()), *span)
                                    .with_help("return a value of type `T`, or use `fail ...` to return an error")),
                            };
                            let v = self.value(e, &inner)?;
                            let agg = self.build_err_result(true, Some((&v, &inner)), None, &inner);
                            self.emit_all_defers()?;
                            self.line(format!("ret {} {}", self.err_result_llvm(&inner), agg));
                            self.terminated=true;
                        }
                    }
                    (want,Some(e))=>{ let v=self.value(e,&want)?; self.emit_all_defers()?; self.line(format!("ret {} {}", self.abi_type(&want), v)); self.terminated=true; }
                    (want,None)=>return Err(Diag::new("E107", format!("expected a `{}` return value", want.name()), *span).with_help("return a value of the declared type"))
                }
            }
            Stmt::Fail(expr, span)=>{
                let cur_ret=self.funcs.get("__current__").map(|s|s.ret.clone()).unwrap_or(Type::Void);
                let inner = match &cur_ret {
                    Type::Err(inner) => inner.as_ref().clone(),
                    Type::Opt(_) => return Err(Diag::new("E122", "`fail` cannot be used in an optional function returning `?T`", *span)
                        .with_help("use `return null` for optionals, or change the return type to `!T` for errors")),
                    _ => return Err(Diag::new("E122", "`fail` can only be used in a function returning `!T`", *span)
                        .with_help("mark the function as fallible, e.g. `-> !i32` or `-> !void`")),
                };
                let (code, msg) = self.eval_error_value(expr)?;
                let agg = self.build_err_result(false, None, Some((&code, &msg)), &inner);
                self.emit_all_defers()?;
                self.line(format!("ret {} {}", self.err_result_llvm(&inner), agg));
                self.terminated=true;
            }
            Stmt::CallElse{call,else_bind,else_body,else_span}=>{
                let rhs_ty = self.expr_type(call)?;
                match rhs_ty {
                    Some(Type::Err(inner_box)) => {
                        let inner = *inner_box;
                        let want = Type::Err(Box::new(inner.clone()));
                        let (_rty, rhs_v) = self.eval(call, Some(want))?;
                        let ok = self.fresh("%t");
                        self.line(format!("{} = extractvalue {} {}, 0", ok, self.err_result_llvm(&inner), rhs_v));
                        let ok_l = self.fresh("ok");
                        let err_l = self.fresh("err");
                        let end_l = self.fresh("call.end");
                        self.cond_br(&ok, &ok_l, &err_l);
                        self.label(&err_l);
                        self.emit_err_handler(&rhs_v, &inner, else_bind, else_body, *else_span)?;
                        self.br(&end_l);
                        self.label(&ok_l);
                        self.br(&end_l);
                        self.label(&end_l);
                    }
                    Some(Type::Opt(_)) => return Err(Diag::new("E102", "an optional call result cannot be handled as a bare statement", call.span())
                        .with_help("bind it with `T value = call() else { ... }`")),
                    Some(other) => return Err(Diag::new("E102", format!("`else` requires a call returning `!T`, found `{}`", other.name()), call.span())
                        .with_help("remove `else` if the call is infallible")),
                    None => return Err(Diag::new("E102", "`else` requires a call returning `!T`", call.span())
                        .with_help("remove `else` if the call is infallible")),
                }
            }
            Stmt::If{cond,then_body,else_body}=>{ let cond_v=self.value(cond,&Type::Bool)?; let then_l=self.fresh("then"); let else_l=self.fresh("else"); let end_l=self.fresh("ifend"); let has_else=!else_body.is_empty(); self.cond_br(&cond_v,&then_l, if has_else{&else_l}else{&end_l}); self.label(&then_l); self.push_scope(); for st in then_body { self.emit_stmt(st)?; } self.pop_scope_with_defers()?; let then_term=self.terminated; self.br(&end_l); let mut else_term=false; if has_else { self.label(&else_l); self.push_scope(); for st in else_body { self.emit_stmt(st)?; } self.pop_scope_with_defers()?; else_term=self.terminated; self.br(&end_l); } if has_else && then_term && else_term { self.terminated=true; } else { self.label(&end_l); } }
            Stmt::While{cond,body}=>{ let cond_l=self.fresh("while.cond"); let body_l=self.fresh("while.body"); let end_l=self.fresh("while.end"); self.br(&cond_l); self.label(&cond_l); let cv=self.value(cond,&Type::Bool)?; self.cond_br(&cv,&body_l,&end_l); self.label(&body_l); self.push_scope(); self.push_loop_boundary(); self.loop_stack.push((end_l.clone(),cond_l.clone())); for st in body { self.emit_stmt(st)?; } self.loop_stack.pop(); self.pop_loop_boundary(); self.pop_scope_with_defers()?; self.br(&cond_l); self.label(&end_l); }
            Stmt::For{init,cond,step,body}=>{ self.push_scope(); self.emit_stmt(init)?; let cond_l=self.fresh("for.cond"); let body_l=self.fresh("for.body"); let step_l=self.fresh("for.step"); let end_l=self.fresh("for.end"); self.br(&cond_l); self.label(&cond_l); let cv=self.value(cond,&Type::Bool)?; self.cond_br(&cv,&body_l,&end_l); self.label(&body_l); self.push_scope(); self.push_loop_boundary(); self.loop_stack.push((end_l.clone(),step_l.clone())); for st in body { self.emit_stmt(st)?; } self.loop_stack.pop(); self.pop_loop_boundary(); self.pop_scope_with_defers()?; self.br(&step_l); self.label(&step_l); self.emit_stmt(step)?; self.br(&cond_l); self.label(&end_l); self.pop_scope_with_defers()?; }
            Stmt::Break(span)=>{ let (brk,_) = self.loop_stack.last().cloned().ok_or_else(|| Diag::new("E010","`break` outside of loop", *span))?; self.emit_defers_to_loop_boundary()?; self.br(&brk); }
            Stmt::Continue(span)=>{ let (_,cont) = self.loop_stack.last().cloned().ok_or_else(|| Diag::new("E010","`continue` outside of loop", *span))?; self.emit_defers_to_loop_boundary()?; self.br(&cont); }
            Stmt::Defer(inner)=>{ if let Some(scope)=self.defers.last_mut() { scope.push((**inner).clone()); } }
            Stmt::DeferBlock(stmts)=>{ if let Some(scope)=self.defers.last_mut() { scope.push(Stmt::DeferBlock(stmts.clone())); } }
            Stmt::Write{target,value}=>{
                if self.freestanding { return Err(Diag::new("E401","io stream writes are not available in freestanding mode", target.span())); }
                self.emit_write(target,value)?;
            }
            Stmt::Match{expr,arms,span}=>{
                let (ty,val)=self.eval(expr,None)?;
                let mut is_payload_enum = false;
                let mut enum_name: Option<String> = None;
                let mut tag_val = val.clone();
                if let Type::Struct(n) = &ty {
                    if self.is_enum(n) {
                        enum_name = Some(n.clone());
                        if self.enum_has_payload(n) {
                            is_payload_enum = true;
                            let t=self.fresh("%t"); self.line(format!("{} = extractvalue {} {}, 0", t, self.enum_llvm_type(n), val));
                            tag_val = t;
                        } else {
                            // plain enum represented as i32 already
                        }
                    }
                }
                if !is_payload_enum {
                    // plain enum/int path
                    let cmp_ty = if matches!(ty, Type::I32) || is_int(&ty) { ty.clone() } else { return Err(Diag::new("E102", format!("match expects an integer/enum value, found `{}`", ty.name()), *span)); };
                    // ensure tag_val is same as val
                    if cmp_ty != Type::I32 && !is_int(&cmp_ty) { return Err(Diag::new("E102", format!("match expects an integer/enum value, found `{}`", ty.name()), *span)); }
                    let end=self.fresh("match.end");
                    let mut next=self.fresh("match.next");
                    let mut has_wild=false;
                    let mut all_terminated=true;
                    let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
                    for (i, arm) in arms.iter().enumerate() {
                        if has_wild { return Err(Diag::new("E102", "match arm after `_` is unreachable", *span)); }
                        let is_last = i + 1 == arms.len();
                        match &arm.pattern {
                            crate::parser::MatchPattern::Wildcard(_) => {
                                has_wild = true;
                                self.push_scope();
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                            }
                            crate::parser::MatchPattern::Int(n, pspan) => {
                                let nv = i64::try_from(*n).map_err(|_| Diag::new("E103","match integer pattern out of range for i64", *pspan))?;
                                if !seen.insert(nv) { return Err(Diag::new("E102", format!("duplicate match pattern `{}`", nv), *pspan)); }
                                let then = self.fresh("match.case");
                                let next_label = if is_last { end.clone() } else { next.clone() };
                                let rhs = self.int_literal(nv as i128, &cmp_ty, *pspan)?;
                                let cmp = self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, {}", cmp, llvm(&cmp_ty), val, rhs));
                                self.cond_br(&cmp, &then, &next_label);
                                self.label(&then);
                                self.push_scope();
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                                if !is_last { self.label(&next_label); next = self.fresh("match.next"); }
                            }
                            crate::parser::MatchPattern::Range(lo, hi, inclusive, pspan) => {
                                let lov = i64::try_from(*lo).map_err(|_| Diag::new("E103","match range lower bound out of range for i64", *pspan))?;
                                let hiv = i64::try_from(*hi).map_err(|_| Diag::new("E103","match range upper bound out of range for i64", *pspan))?;
                                let then = self.fresh("match.case");
                                let next_label = if is_last { end.clone() } else { next.clone() };
                                let rlo = self.int_literal(lov as i128, &cmp_ty, *pspan)?;
                                let rhi = self.int_literal(hiv as i128, &cmp_ty, *pspan)?;
                                let c1 = self.fresh("%t");
                                let ge = if is_unsigned(&cmp_ty) { "icmp uge" } else { "icmp sge" };
                                self.line(format!("{} = {} {} {}, {}", c1, ge, llvm(&cmp_ty), val, rlo));
                                let c2 = self.fresh("%t");
                                let le = match (is_unsigned(&cmp_ty), inclusive) {
                                    (false, true) => "icmp sle", (true, true) => "icmp ule",
                                    (false, false) => "icmp slt", (true, false) => "icmp ult",
                                };
                                self.line(format!("{} = {} {} {}, {}", c2, le, llvm(&cmp_ty), val, rhi));
                                let both = self.fresh("%t");
                                self.line(format!("{} = and i1 {}, {}", both, c1, c2));
                                self.cond_br(&both, &then, &next_label);
                                self.label(&then);
                                self.push_scope();
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                                if !is_last { self.label(&next_label); next = self.fresh("match.next"); }
                            }
                            crate::parser::MatchPattern::EnumVariant(en, variant, bind, pspan) => {
                                let (nv, pty) = self.enum_variant_info(en, variant, *pspan)?;
                                if bind.is_some() && pty.is_none() { return Err(Diag::new("E102", format!("variant `{}.{}` has no payload to bind", en, variant), *pspan)); }
                                if !seen.insert(nv) { return Err(Diag::new("E102", format!("duplicate match pattern `{}.{}`", en, variant), *pspan)); }
                                let then = self.fresh("match.case");
                                let next_label = if is_last { end.clone() } else { next.clone() };
                                let rhs = self.int_literal(nv as i128, &Type::I32, *pspan)?;
                                let cmp = self.fresh("%t"); self.line(format!("{} = icmp eq {} {}, {}", cmp, llvm(&Type::I32), val, rhs));
                                self.cond_br(&cmp, &then, &next_label);
                                self.label(&then);
                                self.push_scope();
                                // plain enum has no payload binding
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                                if !is_last { self.label(&next_label); next = self.fresh("match.next"); }
                            }
                        }
                    }
                    let end_used = !has_wild || !all_terminated;
                    if end_used { self.label(&end); self.terminated = has_wild && all_terminated; } else { self.terminated = true; }
                } else {
                    let ename = enum_name.unwrap_or_else(|| "?".to_string());
                    let end=self.fresh("match.end");
                    let mut next=self.fresh("match.next");
                    let mut has_wild=false;
                    let mut all_terminated=true;
                    let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
                    for (i, arm) in arms.iter().enumerate() {
                        if has_wild { return Err(Diag::new("E102", "match arm after `_` is unreachable", *span)); }
                        let is_last = i + 1 == arms.len();
                        match &arm.pattern {
                            crate::parser::MatchPattern::Wildcard(_) => {
                                has_wild = true;
                                self.push_scope();
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                            }
                            crate::parser::MatchPattern::Int(_, pspan) => {
                                return Err(Diag::new("E102", "integer pattern cannot match a payload enum", *pspan));
                            }
                            crate::parser::MatchPattern::Range(_, _, _, pspan) => {
                                return Err(Diag::new("E102", "integer range pattern cannot match a payload enum", *pspan));
                            }
                            crate::parser::MatchPattern::EnumVariant(en, variant, bind, pspan) => {
                                if *en != ename { return Err(Diag::new("E102", format!("pattern enum `{}` does not match value enum `{}`", en, ename), *pspan)); }
                                let (nv, pty) = self.enum_variant_info(en, variant, *pspan)?;
                                if !seen.insert(nv) { return Err(Diag::new("E102", format!("duplicate match pattern `{}.{}`", en, variant), *pspan)); }
                                let then = self.fresh("match.case");
                                let next_label = if is_last { end.clone() } else { next.clone() };
                                let rhs = self.int_literal(nv as i128, &Type::I32, *pspan)?;
                                let cmp = self.fresh("%t"); self.line(format!("{} = icmp eq i32 {}, {}", cmp, tag_val, rhs));
                                self.cond_br(&cmp, &then, &next_label);
                                self.label(&then);
                                self.push_scope();
                                if let Some(bname)=bind {
                                    let pty = pty.ok_or_else(|| Diag::new("E102", format!("variant `{}.{}` has no payload to bind", en, variant), *pspan))?;
                                    let cast=self.load_payload_from_enum(en, &val, &pty);
                                    let ptr=self.alloca(&pty); self.store(&pty,&cast,&ptr); self.define(bname.clone(), pty, ptr, *pspan)?;
                                }
                                for st in &arm.body { if self.terminated { break; } self.emit_stmt(st)?; }
                                let arm_terminated = self.terminated;
                                if !self.terminated { let _ = self.emit_scope_defers()?; self.br(&end); }
                                self.pop_scope();
                                all_terminated = all_terminated && arm_terminated;
                                if !is_last { self.label(&next_label); next = self.fresh("match.next"); }
                            }
                        }
                    }
                    let end_used = !has_wild || !all_terminated;
                    if end_used { self.label(&end); self.terminated = has_wild && all_terminated; } else { self.terminated = true; }
                }
            }
            Stmt::ExprStmt(e)=>{ match e { Expr::Call{name,type_args,args,span}=>{ self.eval_call(name,type_args,args,*span,None)?; } _=>return Err(Diag::new("E010","expression statement is not supported", e.span())) } }
        }
        Ok(())
    }

    fn emit_func(&mut self,f:&Func)->Result<String,Diag>{
        self.body.clear(); self.scopes.clear(); self.loop_stack.clear(); self.defers.clear(); self.loop_defer_boundaries.clear(); self.obf_bufs.clear(); self.terminated=false; self.push_scope();
        self.funcs.insert("__current__".into(), FnSig{params:f.params.iter().map(|p|p.ty.clone()).collect(), ret:f.ret.clone()});
        for p in &f.params { let ptr=self.alloca(&p.ty); self.store(&p.ty, &format!("%arg_{}", p.name), &ptr); self.define(p.name.clone(), p.ty.clone(), ptr, p.span)?; }
        for st in &f.body { self.emit_stmt(st)?; }
        if !self.terminated {
            match &f.ret {
                Type::Void => {
                    self.emit_all_defers()?;
                    self.line("ret void".into());
                }
                Type::Err(inner) if **inner == Type::Void => {
                    let inner_v = Type::Void;
                    let agg = self.build_err_result(true, None, None, &inner_v);
                    self.emit_all_defers()?;
                    self.line(format!("ret {} {}", self.err_result_llvm(&inner_v), agg));
                }
                Type::Err(_) => {
                    return Err(Diag::new("E107", format!("`{}` must end with `return` or `fail`", f.name), f.span)
                        .with_help("all paths in a fallible function must return a value or `fail`"));
                }
                _ => {
                    return Err(Diag::new("E107", format!("`{}` must end with `return`", f.name), f.span).with_help("add an explicit `return` at the end of the function"));
                }
            }
        }
        let mut attrs = String::new();
        if f.no_mangle { attrs.push_str(" noinline"); }
        if let Some(sec)=&f.section { attrs.push_str(&format!(" section \"{}\"", sec)); }
        let mut sig=format!("define {} @{}(", self.abi_type(&f.ret), f.name);
        for (i,p) in f.params.iter().enumerate(){ if i>0 { sig.push_str(", "); } sig.push_str(&format!("{} %arg_{}", self.abi_type(&p.ty), p.name)); }
        sig.push_str(")"); sig.push_str(&attrs); sig.push_str(" {\nentry:\n"); sig.push_str(&self.body); sig.push_str("}\n"); Ok(sig)
    }
}

fn obf_key() -> u8 {
    use std::io::Read;
    let mut buf = [0u8; 1];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() && buf[0] != 0 { return buf[0]; }
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u8).unwrap_or(0x5a);
    if nanos == 0 { 0x5a } else { nanos }
}

pub fn generate(prog:&Program, triple:&str, freestanding: bool, source_filename: Option<&str>, obf_strings: bool)->Result<String,Diag>{
    let mut g=Gen::default();
    g.freestanding = freestanding;
    g.obf_strings = obf_strings;
    g.obf_key = if obf_strings { obf_key() } else { 0 };
    g.uses = prog.uses.clone();
    g.structs.insert("Error".into(), StructInfo{ name:"Error".into(), fields:vec![("code".into(), Type::I32), ("message".into(), Type::Str)] });
    // register enum names first (so type resolution can recognize them)
    for en in &prog.enums {
        if g.enums.contains_key(&en.name) || g.structs.contains_key(&en.name) {
            return Err(Diag::new("E106", format!("enum `{}` already exists", en.name), en.span).with_help("rename one of the enums or remove the duplicate definition"));
        }
        g.enums.insert(en.name.clone(), en.clone());
    }
    let mut concrete_structs=Vec::new();
    for s in &prog.structs {
        if s.name == "Error" { return Err(Diag::new("E106", "struct `Error` is built in and cannot be redefined", s.span).with_help("rename the struct; `Error` is reserved for fallible handling")); }
        if s.type_params.is_empty() {
            concrete_structs.push(s.clone());
        } else {
            if g.struct_templates.contains_key(&s.name) || g.structs.contains_key(&s.name) {
                return Err(Diag::new("E106", format!("struct `{}` already exists", s.name), s.span).with_help("rename one of the structs or remove the duplicate definition"));
            }
            g.struct_templates.insert(s.name.clone(), s.clone());
        }
    }
    for s in &concrete_structs {
        let mut fields=Vec::new();
        for f in &s.fields {
            fields.push((f.name.clone(), g.resolve_type(&f.ty)?));
        }
        if g.structs.contains_key(&s.name) {
            return Err(Diag::new("E106", format!("struct `{}` already exists", s.name), s.span).with_help("rename one of the structs or remove the duplicate definition"));
        }
        g.structs.insert(s.name.clone(), StructInfo{ name:s.name.clone(), fields });
    }
    // finalize enum infos (payload types may reference structs)
    for en in &prog.enums {
        let mut variants = HashMap::new();
        let mut has_payload = false;
        let mut max_payload_size: usize = 0;
        let mut max_payload_align: usize = 1;
        for v in &en.variants {
            if variants.contains_key(&v.name) {
                return Err(Diag::new("E106", format!("duplicate enum variant `{}.{}`", en.name, v.name), v.span).with_help("rename one of the variants or remove the duplicate"));
            }
            let pty = if let Some(t)=&v.payload {
                has_payload=true;
                let rt=g.resolve_type(t)?;
                let sz=g.sizeof_type(&rt, v.span)?;
                let al=g.alignof_type(&rt, v.span)?;
                max_payload_size = max_payload_size.max(sz);
                max_payload_align = max_payload_align.max(al);
                Some(rt)
            } else { None };
            variants.insert(v.name.clone(), (v.value, pty));
        }
        if max_payload_size == 0 { max_payload_size = 0; max_payload_align = 1; }
        g.enum_infos.insert(en.name.clone(), EnumInfo{variants, has_payload, max_payload_size, max_payload_align});
    }
    let mut concrete_funcs=Vec::new();
    for e in &prog.externs {
        let params:Vec<Type>=e.params.iter().map(|p| g.resolve_type(&p.ty)).collect::<Result<_,_>>()?;
        let ret=g.resolve_type(&e.ret)?;
        g.funcs.insert(e.name.clone(), FnSig{params, ret});
    }
    for f in &prog.funcs {
        if f.type_params.is_empty() {
            if g.funcs.contains_key(&f.name) || g.generic_funcs.contains_key(&f.name) {
                return Err(Diag::new("E106", format!("function `{}` already exists", f.name), f.span).with_help("rename one of the functions or remove the duplicate definition"));
            }
            let lf=g.lower_func(f,&HashMap::new())?;
            g.funcs.insert(lf.name.clone(), FnSig{params:lf.params.iter().map(|p|p.ty.clone()).collect(), ret:lf.ret.clone()});
            concrete_funcs.push(lf);
        } else {
            if g.funcs.contains_key(&f.name) || g.generic_funcs.contains_key(&f.name) {
                return Err(Diag::new("E106", format!("function `{}` already exists", f.name), f.span).with_help("rename one of the functions or remove the duplicate definition"));
            }
            g.generic_funcs.insert(f.name.clone(), f.clone());
        }
    }
    let mut funcs_ir=String::new();
    let mut idx=0usize;
    loop {
        if idx<concrete_funcs.len() {
            let f=concrete_funcs[idx].clone(); idx+=1;
            funcs_ir.push_str(&g.emit_func(&f)?); funcs_ir.push('\n');
        } else if !g.pending_funcs.is_empty() {
            let f=g.pending_funcs.remove(0);
            funcs_ir.push_str(&g.emit_func(&f)?); funcs_ir.push('\n');
        } else { break; }
    }
    let mut out=String::new();
    if let Some(sf)=source_filename { out.push_str(&format!("source_filename = \"{}\"\n", sf)); }
    out.push_str(&format!("target triple = \"{}\"\n", triple)); out.push_str(&g.globals);
    if !freestanding {
        out.push_str("\ndeclare i32 @printf(ptr, ...)\n");
        out.push_str("declare i32 @fprintf(ptr, ...)\n");
        out.push_str("declare i32 @fflush(ptr)\n");
        out.push_str("@stdout = external global ptr\n@stderr = external global ptr\n");
    }
    let mut seen_externs = std::collections::HashSet::new();
    for e in &prog.externs {
        if !seen_externs.insert(e.name.clone()) { continue; }
        let mut sig=format!("declare {} @{}(", g.abi_type(&e.ret), e.name);
        for (i,p) in e.params.iter().enumerate(){ if i>0 { sig.push_str(", "); } sig.push_str(&g.abi_type(&p.ty)); }
        sig.push_str(")\n");
        out.push_str(&sig);
    }
    out.push_str("\n");
    out.push_str(&funcs_ir); Ok(out)
}
