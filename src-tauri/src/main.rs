fn main() {
    // 第一个不是选项的参数当作要预览的 Markdown 文件
    let initial = std::env::args_os()
        .skip(1)
        .find(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(std::path::PathBuf::from);
    mojian_lib::run(initial);
}
