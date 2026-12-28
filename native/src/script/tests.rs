//! What the interpreter makes of scripts. The tables are those of `script/js_tests.blood`.
use super::*;

/// What a script prints, with a mark when it could not be read.
fn told(source: &str) -> String {
    let mut r = Runner::default();
    r.world.now = 1_766_646_000_000.0;
    for (name, value) in [("a", "12.5"), ("b", "007"), ("sum.x", "1"), ("sum.y", "2")] {
        r.world.add(name, || Item { value: value.into(), ..Item::new(name.into(), FieldKind::Text) });
    }
    r.world.add("ok", || Item { value: "Off".into(), states: vec!["Yes".into()], ..Item::new("ok".into(), FieldKind::Check) });
    r.world.event = Event::new("Calculate", Some(0), "12.5".into());
    let ran = r.run(source);
    r.world.messages.join("|") + if ran { "" } else { "|refused" }
}

fn check(all: &[(&str, &str)]) {
    let wrong: Vec<String> = all
        .iter()
        .map(|(source, wanted)| (source, wanted, told(&format!("console.println(String(({source}\n)))"))))
        .filter(|(_, wanted, got)| got != *wanted)
        .map(|(source, wanted, got)| format!("{source}\n    gave {got}\n    not  {wanted}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[rustfmt::skip]
fn the_language_does_what_another_engine_does() {
    // Both columns come from Node 22, which was given each expression.
    check(&[
        ("1+2*3-4/2%3", "5"), ("\"a\"+1+2", "a12"), ("1+2+\"a\"", "3a"), ("0.1+0.2", "0.30000000000000004"), ("\"5\"*\"4\"", "20"),
        ("\"5\"-2", "3"), ("+\"0x1F\"", "31"), ("+\"\"", "0"), ("+\" 12 \"", "12"), ("+\"1,2\"", "NaN"), ("1/0", "Infinity"),
        ("-1/0", "-Infinity"), ("0/0", "NaN"), ("null+1", "1"), ("undefined+1", "NaN"), ("true+true", "2"), ("[]+[]", ""),
        ("[1,2]+3", "1,23"), ("({})+\"\"", "[object Object]"), ("\"b\"+\"a\"+ +\"a\"+\"a\"", "baNaNa"), ("typeof null", "object"),
        ("typeof undefined", "undefined"), ("typeof nothing", "undefined"), ("typeof \"x\"", "string"),
        ("typeof function(){}", "function"), ("typeof []", "object"), ("null==undefined", "true"), ("null===undefined", "false"),
        ("\"1\"==1", "true"), ("\"1\"===1", "false"), ("NaN==NaN", "false"), ("null>=0", "true"), ("\"10\"<\"9\"", "true"),
        ("\"10\"<9", "false"), ("[2]==2", "true"), ("!\"0\"", "false"), ("!!\"\"", "false"), ("!![]", "true"), ("1<2<3", "true"),
        ("3>2>1", "false"), ("5&3|8", "9"), ("~5", "-6"), ("-7>>1", "-4"), ("-7>>>28", "15"), ("1<<31", "-2147483648"), ("7.9|0", "7"),
        ("5^1", "4"), ("4294967297|0", "1"), ("2**10", "1024"), ("1,2,3", "3"), ("void 0", "undefined"), ("0||\"x\"", "x"),
        ("1&&\"y\"", "y"), ("null??\"z\"", "z"), ("1?2:3", "2"), ("\"abc\".length", "3"), ("\"abc\"[1]", "b"), ("\"abc\".charAt(2)", "c"),
        ("\"abc\".charAt(9)", ""), ("\"abc\".charCodeAt(1)", "98"), ("\"hello\".indexOf(\"l\")", "2"),
        ("\"hello\".lastIndexOf(\"l\")", "3"), ("\"hello\".indexOf(\"l\",3)", "3"), ("\"hello\".indexOf(\"zz\")", "-1"),
        ("\"hello\".slice(1,-1)", "ell"), ("\"hello\".slice(-3)", "llo"), ("\"hello\".substring(3,1)", "el"),
        ("\"hello\".substr(1,2)", "el"), ("\"hello\".substr(-3,2)", "ll"), ("\"Straße\".toUpperCase()", "STRASSE"),
        ("\"ÀÉ\".toLowerCase()", "àé"), ("\"  x \".trim()+\"|\"", "x|"), ("\"a,b,,c\".split(\",\").length", "4"),
        ("\"a1b22c\".split(/\\d+/).join(\"|\")", "a|b|c"), ("\"a1b22c\".split(/(\\d+)/).join(\"|\")", "a|1|b|22|c"),
        ("\"abc\".split(\"\").join(\"-\")", "a-b-c"), ("\"abc\".split(/(?:)/).join(\"-\")", "a-b-c"),
        ("\"a-b-c\".replace(\"-\",\"+\")", "a+b-c"), ("\"a-b-c\".replace(/-/g,\"+\")", "a+b+c"),
        ("\"john smith\".replace(/(\\w+)\\s(\\w+)/,\"$2, $1\")", "smith, john"),
        ("\"abc\".replace(/b/,function(m,i){return m.toUpperCase()+i})", "aB1c"), ("\"abc\".replace(/x*/g,\"-\")", "-a-b-c-"),
        ("\"aaa\".replace(/a/g,\"$&$&\")", "aaaaaa"), ("\"$1,234.50\".replace(/[$,]/g,\"\")*2", "2469"),
        ("\"2026-12-25\".match(/(\\d+)-(\\d+)-(\\d+)/).join(\"/\")", "2026-12-25/2026/12/25"), ("\"a1b2\".match(/\\d/g).join()", "1,2"),
        ("\"abc\".match(/z/)", "null"), ("\"abc\".search(/c/)", "2"), ("/^\\d{3}-?\\d{4}$/.test(\"555-1234\")", "true"),
        ("/^(a+)+$/.test(\"aaaa\")", "true"), ("/(a)|(b)/.exec(\"b\").length", "3"), ("/(a)|(b)/.exec(\"b\")[1]", "undefined"),
        ("/\\bfoo\\b/i.test(\"a FOO b\")", "true"), ("/^[^@\\s]+@[^@\\s]+\\.[a-z]{2,}$/i.test(\"me@example.org\")", "true"),
        ("/a.c/.test(\"a\\nc\")", "false"), ("/(\\w)\\1/.exec(\"hello\")[0]", "ll"), ("/x(?=y)/.exec(\"axy\").index", "1"),
        ("/x(?!y)/.test(\"xy\")", "false"), ("/a{2,3}?/.exec(\"aaaa\")[0]", "aa"), ("/[\\]\\-a]+/.exec(\"x]-a\")[0]", "]-a"),
        ("\"x\".concat(1,2)", "x12"), ("\"ab\".repeat(3)", "ababab"), ("\"5\".padStart(3,\"0\")", "005"),
        ("\"5\".padEnd(3)+\"|\"", "5  |"), ("\"abc\".includes(\"b\")", "true"), ("\"abc\".startsWith(\"ab\")", "true"),
        ("\"abc\".endsWith(\"bc\")", "true"), ("(12.345).toFixed(2)", "12.35"), ("(1.005).toFixed(2)", "1.00"),
        ("(-1.5).toFixed(0)", "-2"), ("(1234.5678).toFixed(0)", "1235"), ("(0).toFixed(2)", "0.00"), ("(255).toString(16)", "ff"),
        ("(5).toString(2)", "101"), ("(-255).toString(36)", "-73"), ("(1e21).toString()", "1e+21"), ("1e-7", "1e-7"),
        ("123456789012345680000", "123456789012345680000"), ("0.000001", "0.000001"), ("1.7976931348623157e308*10", "Infinity"),
        ("5e-324", "5e-324"), ("100", "100"), ("1.0", "1"), (".5", "0.5"), ("0xff", "255"), ("010-0", "8"), ("Math.max()", "-Infinity"),
        ("Math.max(1,3,2)", "3"), ("Math.min(1,\"0\")", "0"), ("Math.max(1,NaN)", "NaN"), ("Math.round(2.5)", "3"),
        ("Math.round(-2.5)", "-2"), ("Math.round(1.4999)", "1"), ("Math.floor(-1.5)", "-2"), ("Math.ceil(1.2)", "2"),
        ("Math.abs(-3)", "3"), ("Math.pow(2,0.5)", "1.4142135623730951"), ("Math.sqrt(2)", "1.4142135623730951"),
        ("Math.PI", "3.141592653589793"), ("Math.sign(-3)", "-1"), ("Math.trunc(-3.7)", "-3"), ("[3,1,2].sort().join()", "1,2,3"),
        ("[10,9,1].sort().join()", "1,10,9"), ("[10,9,1].sort(function(a,b){return a-b}).join()", "1,9,10"),
        ("[1,2,3].reverse().join()", "3,2,1"), ("[1,2,3,4].slice(1,3).join()", "2,3"), ("[1,2,3,4].splice(1,2).join()", "2,3"),
        ("[1,[2,3]].concat([4],5).length", "4"), ("[1,2,3].indexOf(2)", "1"), ("[1,2,3].map(function(x){return x*2}).join()", "2,4,6"),
        ("[1,2,3].filter(x=>x>1).join()", "2,3"), ("[1,2,3].reduce((a,b)=>a+b)", "6"), ("[1,2,3].reduce((a,b)=>a+b,10)", "16"),
        ("[1,2,3].some(x=>x>2)", "true"), ("[1,2,3].every(x=>x>2)", "false"), ("[1,null,undefined,2].join(\"-\")", "1---2"),
        ("[1,2,3].length=2", "2"), ("new Array(3).length", "3"), ("new Array(3).join(\"x\")", "xx"), ("Array.isArray([])", "true"),
        ("Object.keys({b:1,a:2}).join()", "b,a"), ("({a:1}).hasOwnProperty(\"a\")", "true"), ("({a:1}).hasOwnProperty(\"b\")", "false"),
        ("\"a\" in {a:1}", "true"), ("\"toString\" in {}", "true"), ("parseInt(\"42px\")", "42"), ("parseInt(\"0x1f\")", "31"),
        ("parseInt(\"101\",2)", "5"), ("parseInt(\"abc\")", "NaN"), ("parseInt(\"-12.9\")", "-12"), ("parseFloat(\"3.14abc\")", "3.14"),
        ("parseFloat(\".5\")", "0.5"), ("parseFloat(\"-1e3x\")", "-1000"), ("parseFloat(\"x\")", "NaN"), ("isNaN(\"x\")", "true"),
        ("isNaN(\"\")", "false"), ("isFinite(\"12\")", "true"), ("Number(\"12px\")", "NaN"), ("Number(null)", "0"),
        ("Number(undefined)", "NaN"), ("Number([])", "0"), ("Number([5])", "5"), ("Number(true)", "1"), ("String(null)", "null"),
        ("String([1,[2,3]])", "1,2,3"), ("String({})", "[object Object]"), ("Boolean(\"\")", "false"), ("escape(\"a b\")", "a%20b"),
        ("encodeURIComponent(\"a b&ü/\")", "a%20b%26%C3%BC%2F"), ("decodeURIComponent(\"a%20b%C3%BC\")", "a bü"),
        ("String.fromCharCode(72,105)", "Hi"), ("new Date(2026,0,31).getMonth()", "0"), ("new Date(2026,1,31).getDate()", "3"),
        ("new Date(2024,1,29).getDay()", "4"), ("new Date(2020,5,15,10,20,30).getMinutes()", "20"),
        ("new Date(2026,11,25)-new Date(2026,11,24)", "86400000"), ("new Date(0).getTime()", "0"), ("new Date(1999,0,1).getYear()", "99"),
        ("new Date(\"junk\").getTime()", "NaN"), ("new Date(2020,0,1)>new Date(2019,0,1)", "true"),
        ("new Date(99,0,1).getFullYear()", "1999"), ("eval(\"1+1\")", "2"), ("eval(\"var q=3;q*2\")", "6"),
        ("new Function(\"a\",\"b\",\"return a+b\")(2,3)", "5"), ("(function(){return arguments.length})(1,2,3)", "3"),
        ("(function f(n){return n<2?n:f(n-1)+f(n-2)})(15)", "610"), ("(function(){return typeof this})()", "object"),
        ("(()=>{let a=1;{let a=2}return a})()", "1"),
        ("(function(){try{throw new Error(\"e1\")}catch(e){return e.message}finally{}})()", "e1"),
        ("(function(){try{return 1}finally{}})()", "1"), ("(function(){try{return 1}finally{return 2}})()", "2"),
        ("(function(){try{null.x}catch(e){return e instanceof TypeError}})()", "true"),
        ("(function(){try{nope()}catch(e){return e.name}})()", "ReferenceError"),
        ("(function(){var s=0;for(var i=0;i<10;i++){if(i==3)continue;if(i==6)break;s+=i}return s})()", "12"),
        ("(function(){var s=\"\";for(var k in {x:1,y:2})s+=k;return s})()", "xy"),
        ("(function(){var s=\"\";for(var k in [7,8])s+=k;return s})()", "01"),
        ("(function(){var s=0;for(const v of [7,8])s+=v;return s})()", "15"), ("(function(){var i=0;do{i++}while(i<5);return i})()", "5"),
        ("(function(){a:for(var i=0;i<3;i++)for(var j=0;j<3;j++)if(j==1)continue a;else if(i==2)break a;return i+\"\"+j})()", "20"),
        ("(function(x){switch(x){case 1:return\"one\";case 2:case 3:return\"few\";default:return\"many\"}})(3)", "few"),
        ("(function(x){var r=\"\";switch(x){case 1:r+=\"1\";default:r+=\"d\";case 2:r+=\"2\"}return r})(9)", "d2"),
        ("(function(){var x=5;x+=2;x*=3;x-=1;x/=4;x%=3;return x})()", "2"),
        ("(function(){var x=\"a\";x+=1;return x++ +\"|\"+x})()", "NaN|NaN"),
        ("(function(){var a=[1];a[3]=4;return a.length+\":\"+a.join()})()", "4:1,,,4"),
        ("(function(){var f=[];for(let i=0;i<3;i++)f.push(function(){return i});return f[0]()+f[2]()})()", "2"),
        ("(function(){var f=[];for(var i=0;i<3;i++)f.push(function(){return i});return f[0]()+f[2]()})()", "6"),
        ("(function(){return h();function h(){return\"up\"}})()", "up"), ("(function(){return typeof v;var v=1})()", "undefined"),
        ("(function(){function P(n){this.n=n}P.prototype.get=function(){return this.n};return new P(4).get()})()", "4"),
        ("(function(){function P(){}return new P() instanceof P})()", "true"),
        ("(function(){var o={a:1,b:{c:2}};delete o.a;return (\"a\" in o)+o.b.c})()", "2"),
        ("(function(){var o={get:function(){return this.v},v:9};return o.get()})()", "9"),
        ("(function(){function f(a){a=5;return arguments[0]}return typeof f})()", "function"),
        ("(function(a,b){return a+b}).call(null,1,2)", "3"), ("(function(a,b){return a+b}).apply(null,[1,2])", "3"),
        ("Math.max.apply(null,[1,5,3])", "5"), ("Array.prototype.slice.call([1,2,3],1).join()", "2,3"),
        ("(function(a=2,b){return a+b})(undefined,1)", "3"), ("`a${1+1}b`", "a2b"), ("\"a\\x41\\u0042\\n\".length", "4"),
        ("'it\\'s'", "it's"), ("\"tab\\tend\".indexOf(\"\\t\")", "3"), ("(function(){return 1\n+1})()", "2"),
        ("(function(){var a=1\nvar b=2\nreturn a+b})()", "3"), ("(function(){if(1)return\"y\"\nelse return\"n\"})()", "y"),
        ("(function(){return\n1})()", "undefined"), ("1 /* c */ + /* d */ 2 // e", "3"), ("({}).x", "undefined"),
        ("[1,2,3][5]", "undefined"), ("[,1].length", "2"), ("\"abc\"<\"abd\"", "true"), ("\"B\"<\"a\"", "true"),
        ("[1,2,3].includes(2)", "true"), ("({a:1,\"b c\":2,3:4})[\"b c\"]", "2"), ("({}).toString()", "[object Object]"),
        ("[1,2].toString()", "1,2"), ("(123.456).toPrecision(4)", "123.5"), ("-0", "0"), ("1/-0", "-Infinity"),
        ("new String(\"ab\").length", "2"), ("new Number(5)+1", "6"), ("typeof new Number(5)", "object"),
        ("\"abc\".localeCompare(\"abd\")", "-1"), ("[5,1,4].sort((a,b)=>b-a)[0]", "5"), ("[1,2,3].find(x=>x>1)", "2"),
        ("[1,2,3].findIndex(x=>x>5)", "-1"), ("[1,2,3].lastIndexOf(3)", "2"), ("[3,4].shift()", "3"), ("[3,4].unshift(1)", "3"),
        ("[3,4].pop()", "4"), ("[3,4].push(1)", "3"), ("\"1.234,56\".replace(/\\./g,\"\").replace(\",\",\".\")*1", "1234.56"),
        ("\"x\"+null+undefined+true", "xnullundefinedtrue"),
        ("new Date(2026,0,1,0,0,0).valueOf()===new Date(\"2026-01-01T00:00:00\").getTime()", "true"),
        ("new Error(\"boom\").toString()", "Error: boom"), ("/a\\/b/g.toString()", "/a\\/b/g"), ("\"a.b.c\".split(\".\",2).join()", "a,b"),
        ("\"aXbX\".split(\"X\").length", "3"), ("0==\"\"", "true"), ("0==\"0\"", "true"), ("\"0\"==false", "true"), ("null==0", "false"),
        ("undefined==0", "false"), ("[]==false", "true"), ("NaN!=NaN", "true"), ("1e3", "1000"), ("9007199254740993", "9007199254740992"),
        ("4.35*100", "434.99999999999994"), ("1.1*3", "3.3000000000000003"), ("1.15.toFixed(1)", "1.1"), ("8.345.toFixed(2)", "8.35"),
        ("0.5.toFixed(0)", "1"), ("1.5.toFixed(0)", "2"), ("2.5.toFixed(0)", "3"), ("(25).toString(36)", "p"),
        ("(0.000123).toString()", "0.000123"), ("123e-20", "1.23e-18"), ("\"\\u{1F600}\".indexOf(\"x\")", "-1"),
    ]);
}

#[test]
#[rustfmt::skip]
fn fields_events_and_the_program_around_them() {
    check(&[
        ("typeof this.getField('a').value", "number"), ("typeof getField('b').value", "string"), ("getField('b').valueAsString", "007"),
        ("getField('none')", "null"), ("getField('a')===getField('a')", "true"),
        ("getField('a').type+getField('ok').type", "textcheckbox"), ("getField('sum').getArray().length", "2"),
        ("(getField('a').value=3,getField('a').value+1)", "4"), ("(getField('a').old=7,getField('a').old)", "7"),
        ("(getField('sum').value=5,getField('sum.x').value+getField('sum.y').value)", "10"),
        ("(getField('a').hidden=true,getField('a').display==1)", "true"),
        ("(getField('ok').checkThisBox(0,true),getField('ok').value)", "Yes"), ("getField('ok').isBoxChecked(0)", "false"),
        ("numFields", "5"), ("getNthFieldName(1)", "b"), ("event.name+event.value*2", "Calculate25"), ("event.target.name", "a"),
        ("AFSimple('AVG',1,2)", "3"), ("AFMakeNumber('1,5')", "1.5"),
        ("util.printf('%.2f|%5d|%-4s|%05d|%x|%%',3.14159,42,'ab',7,255)", "3.14|   42|ab  |00007|ff|%"),
        ("util.printf('%,0.2f %,2.1f',1234567.891,1234.56)", "1,234,567.89 1.234,6"),
        ("util.printd('yyyy-mm-dd',new Date(2026,11,25))", "2026-12-25"), ("util.scand('dd.mm.yyyy','25.12.2026').getMonth()", "11"),
        ("util.scand('dd.mm.yyyy','x')", "null"), ("util.printx('(999) 999-9999','5551234567')", "(555) 123-4567"),
        ("util.printx('>AAA','abc')", "ABC"), ("color.red[0]", "RGB"), ("app.viewerVersion>9", "true"),
        ("typeof app.nothing", "undefined"),
        ("(function(){var t=0;for(var i=0;i<numFields;i++){var f=getField(getNthFieldName(i));if(f.type=='text')t+=Number(f.value)}return t})()", "22.5"),
    ]);
}

#[test]
fn a_script_only_asks_for_what_reaches_further() {
    let mut r = Runner::default();
    r.world.add("a", || Item { value: "1".into(), initial: "0".into(), ..Item::new("a".into(), FieldKind::Text) });
    let source = "app.alert('hi'); app.launchURL('https://example.org/'); this.print(); \
        this.submitForm({cURL:'https://example.org/x',cSubmitAs:'XFDF'}); if(1){getField('a').value=2; resetForm()}";
    assert!(r.run(source));
    assert_eq!((r.world.requests.len(), &r.world.items[0].value[..]), (4, "0"));
    assert_eq!(r.world.requests[0], Request::Alert("hi".into()));
    assert!(matches!(&r.world.requests[3], Request::Submit(s) if s.format == crate::fields::SubmitFormat::Xfdf && s.fields == ["a"]));
    let mut r = Runner::default();
    r.run("while(true) app.alert('again')");
    assert_eq!(r.world.requests.len(), MAX_REQUESTS);
}

#[test]
#[rustfmt::skip]
fn scripts_end_whatever_they_try() {
    let all = [
        "while(true);", "for(;;){}", "var s='x';while(true)s+=s", "var a=[];while(true)a.push(a)", "var a=[];while(true)a=[a,a,a]",
        "function f(){f()}f()", "function f(){try{f()}finally{f()}}f()", "try{while(true);}catch(e){while(true);}",
        "while(true)try{while(true);}finally{continue}", "/^(a+)+$/.test('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaab')",
        "'x'.repeat(1e9)", "new Array(1e6);while(1)new Array(1e6)", "var s='while(1);';eval(s)",
        "var f=function(){return eval('f()')};f()", "var a=[1,2,3];a.sort(function(){while(1);})",
        "'aaaa'.replace(/a/g,function f(){return 'a'.replace(/a/g,f)})", "var o={};o.toString=function(){return o+''};o+''",
        "var i=0;while(1)this['v'+i++]=i", "app.setTimeOut('while(1);',1)", "var s='a';for(var i=0;i<30;i++)s=s.replace(/a/g,'aa')",
        "var a=[1];for(var i=0;i<40;i++)a=a.concat(a)", "a: while(1) while(1) continue a", "for(var k in [1]) while(1);",
        "util.printf('%1000d'+Array(1e6).join('%1000d'),1)", "var p=[];while(1)p.push(/x/.exec('x'))",
        "do{getField('a').value=Math.random()}while(1)", "var t=Array(3e5).join('ab');while(1)t.split('')",
        "while(1)new RegExp('a'+Math.random())",
        "var s=Array(1e6).join('aaaa');while(1)s.length", "var s=Array(1e6).join('1111');while(1)+s", "var s=Array(1e6).join('aa'),t=s+'b',u=s+'b';while(1)t==u",
        "var a=Array(1e6);while(1)a+''==1", "var o={};for(var i=0;i<1e5;i++)o['k'+i]=1;while(1)for(var k in o);", "var s=Array(1e6).join('ab');while(1)s.indexOf(s+'c')",
        "var a=[];for(var i=0;i<1e4;i++)a.push(Array(1e3).join('x')+i);while(1)a.sort()", "var s=Array(1e6).join('a');while(1)s.lastIndexOf('b')",
        "var s=Array(1e5).join('a'),t=Array(1e5).join('$&');while(1)s.replace(/x*/g,t)", "var s=Array(1e6).join('a');while(1)s.replace(/a+/,Array(1e5).join('$&'))",
        "var r=new RegExp('['+Array(1e5).join('b')+']*c');while(1){r.test(Array(1e4).join('x'))}", "var n=Array(5e4).join('n');while(1)AFSimple_Calculate('SUM',[n,n,n])",
        "var f=new Function('var '+Array(9999).join('x').split('').map(function(x,i){return x+i}).join());while(1)f()",
        "var a=Array(1e6);while(1)(function(){}).apply(null,a)",
        "var f=new Function(Array(9999).join('x').split('').map(function(x,i){return x+i}).join(),'');while(1)f()",
    ];
    // A list in itself is no endless text.
    assert!(told("var a=[1];a[1]=a;console.println(a.join()+String(a).length)").len() < 200);
    for s in all {
        let start = std::time::Instant::now();
        let said = told(s);
        assert!(said.contains("too"), "{s} gave {said}");
        assert!(start.elapsed().as_secs() < 30, "{s} took {:?}", start.elapsed());
    }
}

#[test]
fn nesting_is_limited_too() {
    let pairs = [
        ("(", ")"),
        ("[", "]"),
        ("{", "}"),
        ("!", "1"),
        ("f(", ")"),
        ("a=", "1"),
        ("1?", ":1"),
        ("function(){", "}"),
        ("x=>", "x"),
        ("if(1)", ";"),
        ("new ", "x"),
        ("1**", "1"),
        ("a.b[", "]"),
        ("`${", "}`"),
        ("({a(){", "}})"),
        ("/(", ")/"),
    ];
    for (open, close) in pairs {
        told(&format!("{}1{}", open.repeat(20_000), close.repeat(20_000)));
        told(&format!("{}1{}", open.repeat(90), close.repeat(90)));
    }
    told(&format!("console.println({})", "1+".repeat(50_000) + "1"));
    told(&("a".to_owned() + &".b".repeat(50_000)));
    let chain: String = (1..800).map(|i| format!("else if(x=={i})console.println({i});")).collect();
    assert_eq!(told(&format!("var x=700;if(x==0);{chain}")), "700");
    assert_eq!(told("function f(n){return n?1+f(n-1):0}console.println(f(20))"), "20");
}
