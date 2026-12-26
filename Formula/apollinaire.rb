class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.12.2"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.2/apollinaire-v0.12.2-aarch64-apple-darwin.tar.gz"
      sha256 "39087db6c708b688940756d30e6c38c771b9d1b17ff99f631c49bb6deb4bbf86"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.2/apollinaire-v0.12.2-x86_64-apple-darwin.tar.gz"
      sha256 "e7d682ce89112160b53d1dc6d6079734d3adefd5a31917c23cec916c8c35d12e"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.2/apollinaire-v0.12.2-aarch64-unknown-linux-musl.tar.gz"
      sha256 "b9b90da2b71c3972ebc87085725d64b23e6704cbd460748fd5b69e7aaff0a309"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.2/apollinaire-v0.12.2-x86_64-unknown-linux-musl.tar.gz"
      sha256 "90df2f19951e16fa1ea9be5fd4c826ad738e0b0fccc7d36e0dd9f63b9c91a5f1"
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
