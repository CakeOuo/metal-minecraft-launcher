use proc_macro::TokenStream;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{parse_macro_input, DeriveInput, Expr, Lit, LitStr, Meta, Token};

/// 属性宏：为插件结构体生成元数据常量与 `create_plugin` 导出函数。
///
/// 用法：
/// ```ignore
/// #[plugin(id = "hello", name = "Hello Plugin", version = "0.1.0")]
/// #[derive(Default)]
/// struct HelloPlugin;
/// ```
///
/// 要求结构体实现 `Default`，且插件 crate 依赖 `plugin-api`。
#[proc_macro_attribute]
pub fn plugin(attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    let ident = input.ident.clone();

    let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
    let metas = match parser.parse(attr.into()) {
        Ok(metas) => metas,
        Err(err) => return err.to_compile_error().into(),
    };

    let mut id: Option<LitStr> = None;
    let mut name: Option<LitStr> = None;
    let mut version: Option<LitStr> = None;

    for meta in metas {
        let nv = match meta {
            Meta::NameValue(nv) => nv,
            other => {
                return syn::Error::new_spanned(other, "expected key = \"value\"")
                    .to_compile_error()
                    .into();
            }
        };

        let lit = match nv.value {
            Expr::Lit(expr_lit) => match expr_lit.lit {
                Lit::Str(lit) => lit,
                other => {
                    return syn::Error::new_spanned(other, "expected string literal")
                        .to_compile_error()
                        .into();
                }
            },
            other => {
                return syn::Error::new_spanned(other, "expected string literal")
                    .to_compile_error()
                    .into();
            }
        };

        if nv.path.is_ident("id") {
            id = Some(lit);
        } else if nv.path.is_ident("name") {
            name = Some(lit);
        } else if nv.path.is_ident("version") {
            version = Some(lit);
        } else {
            return syn::Error::new_spanned(
                nv.path,
                "unsupported attribute; expected `id`, `name`, or `version`",
            )
                .to_compile_error()
                .into();
        }
    }

    let id_lit = id.unwrap_or_else(|| LitStr::new(&ident.to_string(), ident.span()));
    let name_lit = name.unwrap_or_else(|| id_lit.clone());
    let version_lit = version.unwrap_or_else(|| LitStr::new("0.0.0", ident.span()));

    quote! {
        #input

        pub const PLUGIN_ID: &str = #id_lit;
        pub const PLUGIN_NAME: &str = #name_lit;
        pub const PLUGIN_VERSION: &str = #version_lit;

        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        pub extern "Rust" fn create_plugin() -> *mut dyn ::plugin_api::Plugin {
            Box::into_raw(Box::new(<#ident as ::core::default::Default>::default()))
        }
    }
        .into()
}