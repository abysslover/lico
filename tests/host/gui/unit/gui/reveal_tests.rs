use super::*;

#[test]
fn file_uri_percent_encodes_spaces_reserved_and_utf8() {
    assert_eq!(file_uri("/work/dir/plain-file_1.2~ok.txt"), "file:///work/dir/plain-file_1.2~ok.txt");
    assert_eq!(file_uri("/work/my folder/a#b?c%20d.md"), "file:///work/my%20folder/a%23b%3Fc%2520d.md");
    assert_eq!(file_uri("/work/한글/보고서.pdf"), "file:///work/%ED%95%9C%EA%B8%80/%EB%B3%B4%EA%B3%A0%EC%84%9C.pdf");
    assert_eq!(file_uri("C:/Users/name/file name.txt"), "file:///C%3A/Users/name/file%20name.txt");
}

#[test]
fn parent_dir_extracts_containing_folder() {
    assert_eq!(parent_dir("/work/a/b.txt"), "/work/a");
    assert_eq!(parent_dir("/b.txt"), "/");
    assert_eq!(parent_dir("relative.txt"), "/");
}
