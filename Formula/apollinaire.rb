class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.12.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.0/apollinaire-v0.12.0-aarch64-apple-darwin.tar.gz"
      sha256 "6381a7db6b67716926852e66756208700c0e64efb759e89cebdf509a1ee589a9"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.0/apollinaire-v0.12.0-x86_64-apple-darwin.tar.gz"
      sha256 "070c81f39c1eaeb53b707f8369f9ab22ac72565abf9d71d5c039b1890943a048"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.0/apollinaire-v0.12.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "679fc03fe397e3a515769194132143706f3a4946ffde1f62bb15ae0b19be9dd6"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.0/apollinaire-v0.12.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "93ffe313543f075b6281c7354ab61654e49fbc63c6f5293b7565f924cce7b4a0"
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
