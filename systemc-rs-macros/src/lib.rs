//! `systemc-rs` 的可选属性宏。

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{
    parenthesized, parse_macro_input, Attribute, Error, FnArg, Ident, ImplItem, ItemImpl, Result,
    ReturnType, Token, Type,
};

/// 包装 `#[sc_ctor]`，并注册同步 `#[thread]` 与 `#[cthread]` 进程。
#[proc_macro_attribute]
pub fn sc_module(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(proc_macro2::Span::call_site(), "#[sc_module] 不接受参数")
            .into_compile_error()
            .into();
    }
    let mut item = parse_macro_input!(input as ItemImpl);
    let mut constructor = None;
    let mut registrations = Vec::new();
    for member in &mut item.items {
        let ImplItem::Fn(method) = member else {
            continue;
        };
        if take_attr(&mut method.attrs, "sc_ctor").is_some() {
            if constructor.is_some() {
                return Error::new_spanned(&method.sig, "每个模块只能有一个 #[sc_ctor]")
                    .into_compile_error()
                    .into();
            }
            if method.sig.ident != "new" || !method.sig.inputs.is_empty() {
                return Error::new_spanned(&method.sig, "#[sc_ctor] 目前要求 fn new()")
                    .into_compile_error()
                    .into();
            }
            method.sig.ident = syn::Ident::new("__sc_ctor_new", method.sig.ident.span());
            constructor = Some(method.vis.clone());
        }
        let cthread = take_attr(&mut method.attrs, "cthread");
        let reset = take_attr(&mut method.attrs, "reset");
        if let Some(attr) = cthread {
            let edge = match attr.parse_args::<ClockEdge>() {
                Ok(edge) => edge,
                Err(error) => return error.into_compile_error().into(),
            };
            let reset = match reset
                .as_ref()
                .map(Attribute::parse_args::<Reset>)
                .transpose()
            {
                Ok(reset) => reset,
                Err(error) => return error.into_compile_error().into(),
            };
            match prepare_cthread(method, edge, reset) {
                Ok(registration) => registrations.push(registration),
                Err(error) => return error.into_compile_error().into(),
            }
        } else if reset.is_some() {
            return Error::new_spanned(&method.sig, "#[reset] 必须搭配 #[cthread]")
                .into_compile_error()
                .into();
        }
        if take_attr(&mut method.attrs, "thread").is_some() {
            match prepare_thread(method) {
                Ok(registration) => registrations.push(registration),
                Err(error) => return error.into_compile_error().into(),
            }
        }
    }
    let Some(visibility) = constructor else {
        return Error::new_spanned(item.self_ty, "#[sc_module] 缺少 #[sc_ctor]")
            .into_compile_error()
            .into();
    };
    let generated = quote! {
        #visibility fn new() -> ::std::rc::Rc<Self> {
            static __SC_NEXT_ID: ::std::sync::atomic::AtomicUsize =
                ::std::sync::atomic::AtomicUsize::new(0);
            let __sc_this = ::std::rc::Rc::new(Self::__sc_ctor_new());
            let __sc_name = ::std::format!(
                "{}_{}",
                ::std::any::type_name::<Self>(),
                __SC_NEXT_ID.fetch_add(1, ::std::sync::atomic::Ordering::Relaxed),
            );
            let __sc_module = ::systemc_rs::Module::new(&__sc_name);
            #(#registrations)*
            let _ = ::std::boxed::Box::leak(::std::boxed::Box::new(__sc_module));
            __sc_this
        }
    };
    match syn::parse2(generated) {
        Ok(method) => {
            item.items.push(ImplItem::Fn(method));
            quote!(#item).into()
        }
        Err(error) => error.into_compile_error().into(),
    }
}

fn prepare_cthread(
    method: &syn::ImplItemFn,
    edge: ClockEdge,
    reset: Option<Reset>,
) -> Result<proc_macro2::TokenStream> {
    if method.sig.asyncness.is_some() {
        return Err(Error::new_spanned(
            &method.sig,
            "#[cthread] 使用同步 fn，每次时钟沿调用一次",
        ));
    }
    if method.sig.inputs.len() != 1
        || !matches!(method.sig.inputs.first(), Some(FnArg::Receiver(receiver))
            if receiver.reference.is_some() && receiver.mutability.is_none())
    {
        return Err(Error::new_spanned(
            &method.sig,
            "#[cthread] 只支持 fn(&self)",
        ));
    }
    match &method.sig.output {
        ReturnType::Default => {}
        ReturnType::Type(_, ty) if matches!(&**ty, Type::Tuple(tuple) if tuple.elems.is_empty()) => {
        }
        _ => {
            return Err(Error::new_spanned(
                &method.sig.output,
                "#[cthread] 必须返回 ()",
            ))
        }
    }

    let name = &method.sig.ident;
    let clock = edge.clock;
    let clock_event = format_ident!("{}edge_event", edge.edge);
    let mut events = vec![quote!(__sc_process_this.#clock.#clock_event())];
    let mut dont_initialize = true;
    let mut initial_declaration = quote!();
    let mut initial_guard = quote!();
    if let Some(reset) = reset {
        let signal = reset.signal;
        let active = reset.active;
        let event = if active {
            format_ident!("posedge_event")
        } else {
            format_ident!("negedge_event")
        };
        events.push(quote!(__sc_process_this.#signal.#event()));
        dont_initialize = false;
        initial_declaration = quote!(let mut __sc_initial = true;);
        initial_guard = quote! {
            if __sc_initial {
                __sc_initial = false;
                if __sc_callback_this.#signal.read() != #active {
                    return;
                }
            }
        };
    }
    Ok(quote! {{
        let __sc_process_this = ::std::rc::Rc::clone(&__sc_this);
        let __sc_events = [#(#events),*];
        __sc_module.method(
            ::std::stringify!(#name),
            &__sc_events,
            #dont_initialize,
            {
                let __sc_callback_this = ::std::rc::Rc::clone(&__sc_process_this);
                #initial_declaration
                move || {
                    #initial_guard
                    __sc_callback_this.#name()
                }
            },
        );
    }})
}

fn prepare_thread(method: &syn::ImplItemFn) -> Result<proc_macro2::TokenStream> {
    if method.sig.asyncness.is_some() {
        return Err(Error::new_spanned(
            &method.sig,
            "#[thread] 使用同步 fn，直接调用现有 wait 系列函数",
        ));
    }
    if method.sig.inputs.len() != 1
        || !matches!(method.sig.inputs.first(), Some(FnArg::Receiver(receiver))
            if receiver.reference.is_some() && receiver.mutability.is_none())
    {
        return Err(Error::new_spanned(
            &method.sig,
            "#[thread] 只支持 fn(&self)",
        ));
    }
    match &method.sig.output {
        ReturnType::Default => {}
        ReturnType::Type(_, ty) if matches!(&**ty, Type::Tuple(tuple) if tuple.elems.is_empty()) => {
        }
        _ => {
            return Err(Error::new_spanned(
                &method.sig.output,
                "#[thread] 必须返回 ()",
            ))
        }
    }

    let name = &method.sig.ident;
    Ok(quote! {{
        let __sc_process_this = ::std::rc::Rc::clone(&__sc_this);
        __sc_module.thread(
            ::std::stringify!(#name),
            &[],
            {
                let __sc_callback_this = ::std::rc::Rc::clone(&__sc_process_this);
                move || __sc_callback_this.#name()
            },
        );
    }})
}

fn take_attr(attrs: &mut Vec<Attribute>, name: &str) -> Option<Attribute> {
    let index = attrs.iter().position(|attr| attr.path().is_ident(name))?;
    Some(attrs.remove(index))
}

struct ClockEdge {
    clock: Ident,
    edge: Ident,
}

impl Parse for ClockEdge {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let clock = input.parse()?;
        input.parse::<Token![.]>()?;
        let edge: Ident = input.parse()?;
        let edge = match edge.to_string().as_str() {
            "pos" => format_ident!("pos"),
            "neg" => format_ident!("neg"),
            _ => return Err(Error::new(edge.span(), "时钟沿只能是 pos() 或 neg()")),
        };
        let content;
        parenthesized!(content in input);
        if !content.is_empty() {
            return Err(Error::new(content.span(), "时钟沿不接受参数"));
        }
        Ok(Self { clock, edge })
    }
}

struct Reset {
    signal: Ident,
    active: bool,
}

impl Parse for Reset {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let signal = input.parse()?;
        input.parse::<Token![,]>()?;
        let level: Ident = input.parse()?;
        let active = match level.to_string().as_str() {
            "high" => true,
            "low" => false,
            _ => return Err(Error::new(level.span(), "复位电平只能是 high 或 low")),
        };
        Ok(Self { signal, active })
    }
}
