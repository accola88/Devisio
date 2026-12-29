//! Reads the text files of Steam: nested blocks of quoted keys and values.

/// Steam needs less than ten. A damaged file must not fill the stack.
const DEEPEST: usize = 64;

#[derive(Debug, Default)]
pub struct Block {
    entries: Vec<(String, Entry)>,
}

#[derive(Debug)]
enum Entry {
    Text(String),
    Block(Block),
}

impl Block {
    pub fn read(text: &str) -> Self {
        Self::entries(&mut tokens(text).into_iter(), 0)
    }

    fn entries(tokens: &mut impl Iterator<Item = Token>, depth: usize) -> Self {
        let mut block = Self::default();
        while let Some(Token::Text(key)) = tokens.next() {
            match tokens.next() {
                Some(Token::Text(value)) => block.entries.push((key, Entry::Text(value))),
                Some(Token::Open) if depth < DEEPEST => block.entries.push((key, Entry::Block(Self::entries(tokens, depth + 1)))),
                _ => break,
            }
        }
        block
    }

    /// Steam does not always write a key with the same case.
    fn find(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, entry)| entry)
    }

    pub fn block(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |block, key| match block.find(key)? {
            Entry::Block(inner) => Some(inner),
            Entry::Text(_) => None,
        })
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.find(key)? {
            Entry::Text(text) => Some(text),
            Entry::Block(_) => None,
        }
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Self> {
        self.entries.iter().filter_map(|(_, entry)| match entry {
            Entry::Block(block) => Some(block),
            Entry::Text(_) => None,
        })
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut word = String::new();
                while let Some(c) = chars.next().filter(|c| *c != '"') {
                    word.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
                }
                out.push(Token::Text(word));
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_a_file_that_nests_without_end() {
        assert!(Block::read(&"\"a\"\n{\n".repeat(200_000)).block(&["a", "a"]).is_some());
    }

    #[test]
    fn reads_nested_blocks() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/a b/\\\"c\\\"\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"7\"\t\"1\"\n\t\t}\n\t}\n\t\"1\"\n\t{\n\t\t\"Path\"\t\"/d\"\n\t}\n}\n";
        let file = Block::read(text);
        let folders = file.block(&["LibraryFolders"]).unwrap();
        let paths: Vec<_> = folders.blocks().filter_map(|b| b.text("path")).collect();
        assert_eq!(paths, ["/a b/\"c\"", "/d"]);
        assert_eq!(file.block(&["libraryfolders", "0", "apps"]).unwrap().text("7"), Some("1"));
    }

    #[test]
    fn survives_a_cut_file() {
        assert!(Block::read("\"a\" { \"b\"").block(&["a"]).is_some());
        assert!(Block::read("}}{\"").block(&["a"]).is_none());
    }
}
