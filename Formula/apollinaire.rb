class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.12.1"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.1/apollinaire-v0.12.1-aarch64-apple-darwin.tar.gz"
      sha256 "e31135652db26f0b3b103592b7a26c61fc704060402c026ca2dab1e33f8711d2"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.1/apollinaire-v0.12.1-x86_64-apple-darwin.tar.gz"
      sha256 "098e8c1a698700a1c5fbd15d0e2dea31ae7b8252ca505ef9889057bd28b8835a"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.1/apollinaire-v0.12.1-aarch64-unknown-linux-musl.tar.gz"
      sha256 "d0828b382730ad850c4f65242ce6dfe328c57ca0263862ae4b49b3008fe153cc"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.1/apollinaire-v0.12.1-x86_64-unknown-linux-musl.tar.gz"
      sha256 "e4ffd99d164b55bd63c1dba469f37912cb14022362f204f8d7ff403f74abed5d"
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
