use autoflow::Job;
fn main() {
    let mut args = std::env::args().skip(1);
    let j = Job {
        source: args.next().unwrap().into(),
        dest: args.next().unwrap().into(),
        action: "ocr".into(),
        trigger: "arrival".into(),
        history: vec![],
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    for execute in [false, true, true] {
        println!("{:?}", j.process(execute, &stop))
    }
}
