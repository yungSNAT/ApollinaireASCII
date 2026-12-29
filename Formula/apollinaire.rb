class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.17.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.17.0/apollinaire-v0.17.0-aarch64-apple-darwin.tar.gz"
      sha256 "b0d1632bc232845911cd252eeecfe6eb7910efa2c5cb7a363f0e7bb6f099634a"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.17.0/apollinaire-v0.17.0-x86_64-apple-darwin.tar.gz"
      sha256 "82b9e9c0382d9066f5380a8189155b419056f46dc4712bf6695608cff88decce"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.17.0/apollinaire-v0.17.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "b504b1648a9b05af901b9c18e3ac2d80474057bb816ca82d58f0d0db599b9507"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.17.0/apollinaire-v0.17.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "6cf7b0252f6b3de97a029595c82f4cb12e804cb0656af42e6fa68da268c6187d"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
